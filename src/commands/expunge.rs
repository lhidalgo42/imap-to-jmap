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

use jmap_client::{
    core::query,
    email::{query::Filter, Property},
};

use crate::{
    core::{
        client::{SelectedMailbox, Session, SessionData},
        receiver::{Request, Token},
        Command, Flag, IntoStatusResponse, ResponseCode, StatusResponse,
    },
    parser::parse_sequence_set,
    protocol::{expunge::Response, select::Exists, Sequence},
};

use super::search::SavedSearch;

impl Session {
    pub async fn handle_expunge(
        &mut self,
        request: Request<Command>,
        is_uid: bool,
    ) -> Result<(), ()> {
        let (data, mailbox) = self.state.select_data();

        // Parse sequence to operate on
        let sequence = match (is_uid, request.tokens.as_slice()) {
            (false, []) => None,
            (true, [Token::Argument(value)]) => match parse_sequence_set(value) {
                Ok(sequence) => Some(sequence),
                Err(_) => {
                    return self
                        .write_bytes(
                            StatusResponse::bad("Invalid UID set.")
                                .with_tag(request.tag)
                                .into_bytes(),
                        )
                        .await
                }
            },
            _ => {
                return self
                    .write_bytes(
                        StatusResponse::bad("Invalid EXPUNGE arguments.")
                            .with_tag(request.tag)
                            .into_bytes(),
                    )
                    .await
            }
        };

        let jmap_state = match data.expunge(mailbox.clone(), sequence).await {
            Ok(jmap_state) => jmap_state,
            Err(response) => {
                return self
                    .write_bytes(response.with_tag(request.tag).into_bytes())
                    .await;
            }
        };

        // Remove saved searches
        *mailbox.saved_search.lock() = SavedSearch::None;

        match data.synchronize_messages(mailbox.id.clone()).await {
            Ok(mut new_state) => {
                let mut buf = Vec::with_capacity(64);

                {
                    let mut deleted_ids = Vec::new();
                    let mut state = mailbox.state.lock();

                    for (seqnum, uid) in state.imap_uids.iter().enumerate() {
                        if !new_state.imap_uids.contains(uid) {
                            deleted_ids.push(if self.is_qresync {
                                *uid
                            } else {
                                (seqnum + 1) as u32
                            });
                        }
                    }

                    if !deleted_ids.is_empty() || state.total_messages != new_state.total_messages {
                        if !deleted_ids.is_empty() {
                            deleted_ids.sort_unstable();
                            Response {
                                is_qresync: self.is_qresync,
                                ids: deleted_ids,
                            }
                            .serialize_to(&mut buf);
                        }
                        Exists {
                            total_messages: new_state.total_messages,
                        }
                        .serialize(&mut buf);
                    }

                    new_state.last_state = jmap_state;
                    *state = new_state;
                }

                self.write_bytes(
                    StatusResponse::completed(Command::Expunge(is_uid))
                        .with_tag(request.tag)
                        .serialize(buf),
                )
                .await
            }
            Err(response) => {
                self.write_bytes(response.with_tag(request.tag).into_bytes())
                    .await
            }
        }
    }
}

impl SessionData {
    pub async fn expunge(
        &self,
        mailbox: Arc<SelectedMailbox>,
        sequence: Option<Sequence>,
    ) -> crate::core::Result<String> {
        if self.core.mailflare {
            let folder = mailbox.id.mailbox_id.as_deref().ok_or_else(|| {
                StatusResponse::no("Select a real folder before expunging.")
                    .with_code(ResponseCode::Cannot)
            })?;
            let candidates: Vec<String> = match sequence {
                Some(sequence) => mailbox
                    .sequence_to_jmap(&sequence, true)
                    .await?
                    .keys()
                    .cloned()
                    .collect(),
                None => mailbox.state.lock().jmap_ids.clone(),
            };
            let mut marked = Vec::new();
            for id in candidates {
                if self
                    .core
                    .deleted_flag(&mailbox.id, &id)
                    .map_err(|_| StatusResponse::database_failure())?
                {
                    marked.push(id);
                }
            }
            if marked.is_empty() {
                return self.get_jmap_state(&mailbox.id.account_id).await;
            }
            let limit = self
                .client
                .session()
                .core_capabilities()
                .map(|c| c.max_objects_in_get().min(c.max_objects_in_set()))
                .unwrap_or(500)
                .max(1);
            let mut state = String::new();
            for chunk in marked.chunks(limit) {
                let mut get = self.client.build();
                get.get_email()
                    .account_id(&mailbox.id.account_id)
                    .ids(chunk.iter().cloned())
                    .properties([Property::Id, Property::MailboxIds]);
                let response = get
                    .send_get_email()
                    .await
                    .map_err(|e| e.into_status_response())?;
                let ids: Vec<_> = response
                    .list()
                    .iter()
                    .filter_map(|email| {
                        email
                            .mailbox_ids()
                            .contains(&folder)
                            .then(|| email.id())
                            .flatten()
                    })
                    .collect();
                state = response.state().to_string();
                if ids.is_empty() {
                    continue;
                }
                let mut set = self.client.build();
                set.set_email()
                    .account_id(&mailbox.id.account_id)
                    .if_in_state(&state)
                    .destroy(ids.iter().copied());
                let mut result = set
                    .send_set_email()
                    .await
                    .map_err(|e| e.into_status_response())?;
                state = result.take_new_state();
                for id in ids {
                    result.destroyed(id).map_err(|e| e.into_status_response())?;
                    self.core
                        .set_deleted_flag(&mailbox.id, id, false)
                        .map_err(|_| StatusResponse::database_failure())?;
                }
            }
            return Ok(state);
        }
        let mut request = self.client.build();
        let result_ref = request
            .query_email()
            .account_id(&mailbox.id.account_id)
            .filter(query::Filter::and({
                let mut filters = vec![Filter::has_keyword(Flag::Deleted.to_jmap())];

                if let Some(mailbox_id) = &mailbox.id.mailbox_id {
                    filters.push(Filter::in_mailbox(mailbox_id));
                }

                if let Some(sequence) = sequence {
                    filters.push(Filter::id(
                        mailbox
                            .sequence_to_jmap(&sequence, true)
                            .await?
                            .into_iter()
                            .map(|(k, _)| k),
                    ));
                }

                filters
            }))
            .result_reference();
        request
            .set_email()
            .account_id(&mailbox.id.account_id)
            .destroy_ref(result_ref);
        let mut response = request
            .send()
            .await
            .map_err(|err| err.into_status_response())?
            .unwrap_method_responses();
        if response.len() != 2 {
            return Err(StatusResponse::no("Invalid JMAP server response")
                .with_code(ResponseCode::ContactAdmin));
        }

        Ok(response
            .pop()
            .unwrap()
            .unwrap_set_email()
            .map_err(|err| err.into_status_response())?
            .take_new_state())
    }
}
