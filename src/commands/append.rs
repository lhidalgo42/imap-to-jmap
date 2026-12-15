/*
 * Copyright (c) 2020-2022, Stalwart Labs Ltd.
 *
 * This file is part of the Stalwart IMAP Server.
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU Affero General Public License as
 * published by the Free Software Foundation, either version 3 of
 * the License, or (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
 * GNU Affero General Public License for more details.
 * in the LICENSE file at the top-level directory of this distribution.
 * You should have received a copy of the GNU Affero General Public License
 * along with this program.  If not, see <http://www.gnu.org/licenses/>.
 *
 * You can be released from the requirements of the AGPLv3 license by
 * purchasing a commercial license. Please contact licensing@stalw.art
 * for more details.
 */

use std::sync::Arc;

use jmap_client::{client::Client, mailbox::Role};
use tracing::debug;

use crate::{
    core::{
        client::Session, message::MappingOptions, receiver::Request, Command, IntoStatusResponse,
        ResponseCode, StatusResponse,
    },
    protocol::select::Exists,
};

impl Session {
    pub async fn handle_append(&mut self, request: Request<Command>) -> Result<(), ()> {
        match request.parse_append() {
            Ok(arguments) => {
                let (data, selected_mailbox) = self.state.session_mailbox_data();

                // Refresh mailboxes
                if let Err(err) = data.synchronize_mailboxes(false, false).await {
                    debug!("Failed to refresh mailboxes: {}", err);
                    return self
                        .write_bytes(
                            err.into_status_response()
                                .with_tag(arguments.tag)
                                .into_bytes(),
                        )
                        .await;
                }

                // Obtain mailbox
                let mailbox =
                    if let Some(mailbox) = data.get_mailbox_by_name(&arguments.mailbox_name) {
                        if mailbox.mailbox_id.is_some() {
                            Arc::new(mailbox)
                        } else {
                            return self
                                .write_bytes(
                                    StatusResponse::no(
                                        "Appending messages to this mailbox is not allowed.",
                                    )
                                    .with_tag(arguments.tag)
                                    .with_code(ResponseCode::Cannot)
                                    .into_bytes(),
                                )
                                .await;
                        }
                    } else {
                        return self
                            .write_bytes(
                                StatusResponse::no("Mailbox does not exist.")
                                    .with_tag(arguments.tag)
                                    .with_code(ResponseCode::TryCreate)
                                    .into_bytes(),
                            )
                            .await;
                    };

                let dest = mailbox.mailbox_id.as_deref().unwrap();
                let drafts = if data.core.mailflare {
                    dest.rsplit_once('~').and_then(|(root, role)| {
                        if role != "sent" {
                            return None;
                        }
                        let id = format!("{root}~drafts");
                        data.mailboxes
                            .lock()
                            .iter()
                            .any(|account| {
                                account.account_id == mailbox.account_id
                                    && account
                                        .mailbox_data
                                        .get(&id)
                                        .is_some_and(|m| m.role == Role::Drafts)
                            })
                            .then_some(id)
                    })
                } else {
                    None
                };

                // Check if mailbox is selected
                let is_dest_selected = matches!(&selected_mailbox, Some(selected_mailbox)
                                if selected_mailbox.id.as_ref() == mailbox.as_ref());

                tokio::spawn(async move {
                    let mut created_jmap_ids = Vec::with_capacity(arguments.messages.len());
                    let mut response =
                        StatusResponse::completed(Command::Append).with_tag(arguments.tag);

                    for message in arguments.messages {
                        let dest = mailbox.mailbox_id.as_deref().unwrap();
                        // Mail sent through the SMTP bridge is already in Sent; a client's
                        // own Sent upload of it is acknowledged instead of filed twice.
                        // A receipt is useful only while the message still belongs to this Sent folder.
                        let receipt = drafts
                            .as_ref()
                            .and(data.core.submission_receipts.as_deref())
                            .and_then(|dir| {
                                let parsed = mail_parser::Message::parse(&message.message)?;
                                let scope = format!(
                                    "{}\0{}\0{}",
                                    mailbox.account_id,
                                    dest,
                                    parsed.get_message_id()?
                                );
                                let digest =
                                    ring::digest::digest(&ring::digest::SHA256, scope.as_bytes());
                                let hex: String =
                                    digest.as_ref().iter().map(|b| format!("{b:02x}")).collect();
                                std::fs::read_to_string(format!("{dir}/{hex}.sent")).ok()
                            })
                            .filter(|id| id.starts_with("msg_"));
                        if let Some(id) = receipt {
                            let mut request = data.client.build();
                            request
                                .get_email()
                                .account_id(&mailbox.account_id)
                                .ids([&id]);
                            match request.send_get_email().await {
                                Ok(result)
                                    if result.list().iter().any(|email| {
                                        email.id() == Some(&id)
                                            && email.mailbox_ids().contains(&dest)
                                    }) =>
                                {
                                    created_jmap_ids.push(id);
                                    continue;
                                }
                                Ok(_) => (),
                                Err(error) => {
                                    response = error
                                        .into_status_response()
                                        .with_tag(response.tag.unwrap());
                                    break;
                                }
                            }
                        }
                        let result = append_message(
                            &data.client,
                            &mailbox.account_id,
                            message.message,
                            [drafts.as_deref().unwrap_or(dest)],
                            message.flags.iter().map(|f| f.to_jmap()).into(),
                            message.received_at,
                        )
                        .await;
                        let result = match result {
                            Ok((email, _)) if drafts.is_some() => {
                                let id = email.id().unwrap_or_default().to_owned();
                                let mut request = data.client.build();
                                request
                                    .set_email()
                                    .account_id(&mailbox.account_id)
                                    .update(&id)
                                    .mailbox_ids([dest]);
                                // ponytail: on ambiguous write failure leave the draft recoverable;
                                // never resend the MIME or destroy a potentially filed message.
                                request.send_set_email().await.and_then(|mut response| {
                                    response.updated(&id)?;
                                    Ok((email, response.take_new_state()))
                                })
                            }
                            result => result,
                        };
                        match result {
                            Ok((mut email, new_state)) => {
                                // Update last known state for the selected mailbox
                                if is_dest_selected {
                                    selected_mailbox.as_ref().unwrap().state.lock().last_state =
                                        new_state;
                                }

                                let jmap_id = email.take_id();
                                if !jmap_id.is_empty() {
                                    created_jmap_ids.push(jmap_id);
                                }
                            }
                            Err(err) => {
                                response =
                                    err.into_status_response().with_tag(response.tag.unwrap());
                                break;
                            }
                        }
                    }

                    if !created_jmap_ids.is_empty() {
                        let uids = if let Ok((_, uids)) = data
                            .core
                            .jmap_to_imap(
                                mailbox.clone(),
                                created_jmap_ids,
                                MappingOptions::AddIfMissing,
                            )
                            .await
                        {
                            uids
                        } else {
                            data.write_bytes(
                                StatusResponse::database_failure()
                                    .with_tag(response.tag.unwrap())
                                    .into_bytes(),
                            )
                            .await;
                            return;
                        };

                        // Message was appended to the current mailbox, obtain total count
                        let uid_validity = match selected_mailbox {
                            Some(selected_mailbox)
                                if selected_mailbox.id.as_ref() == mailbox.as_ref() =>
                            {
                                // Mailbox is out of sync
                                let new_state = match data
                                    .synchronize_messages(selected_mailbox.id.clone())
                                    .await
                                {
                                    Ok(new_state) => new_state,
                                    Err(err) => {
                                        data.write_bytes(
                                            err.with_tag(response.tag.unwrap()).into_bytes(),
                                        )
                                        .await;
                                        return;
                                    }
                                };
                                let (new_message_count, _) = selected_mailbox.synchronize_uids(
                                    new_state.jmap_ids,
                                    new_state.imap_uids,
                                    false,
                                );

                                if let Some(new_message_count) = new_message_count {
                                    data.write_bytes(
                                        Exists {
                                            total_messages: new_message_count,
                                        }
                                        .into_bytes(),
                                    )
                                    .await;
                                }

                                new_state.uid_validity
                            }
                            _ => {
                                if let Ok((uid_validity, _)) = data.core.uids(mailbox.clone()).await
                                {
                                    uid_validity
                                } else {
                                    data.write_bytes(
                                        StatusResponse::database_failure()
                                            .with_tag(response.tag.unwrap())
                                            .into_bytes(),
                                    )
                                    .await;
                                    return;
                                }
                            }
                        };

                        response =
                            response.with_code(ResponseCode::AppendUid { uid_validity, uids });
                    }
                    data.write_bytes(response.into_bytes()).await;
                });
                Ok(())
            }
            Err(response) => self.write_bytes(response.into_bytes()).await,
        }
    }
}

async fn append_message<T, U, V, W>(
    client: &Client,
    account_id: &str,
    raw_message: Vec<u8>,
    mailbox_ids: T,
    keywords: Option<V>,
    received_at: Option<i64>,
) -> jmap_client::Result<(jmap_client::email::Email, String)>
where
    T: IntoIterator<Item = U>,
    U: Into<String>,
    V: IntoIterator<Item = W>,
    W: Into<String>,
{
    let blob_id = client
        .upload(Some(account_id), raw_message, Some("message/rfc822"))
        .await?
        .take_blob_id();
    let mut request = client.build();
    let import_request = request
        .import_email()
        .account_id(account_id)
        .email(blob_id)
        .mailbox_ids(mailbox_ids);

    if let Some(keywords) = keywords {
        import_request.keywords(keywords);
    }

    if let Some(received_at) = received_at {
        import_request.received_at(received_at);
    }

    let id = import_request.create_id();
    let mut response = request
        .send_single::<jmap_client::email::import::EmailImportResponse>()
        .await?;

    Ok((response.created(&id)?, response.take_new_state()))
}
