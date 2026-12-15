# ⚠️ Repository Archived ⚠️

**This repository has been archived and is no longer maintained.**

Development for this IMAP-to-JMAP proxy has been moved to the [Stalwart Mail Server repository](https://github.com/stalwartlabs/mail-server), where ongoing updates and improvements will take place.

Thank you for your interest and contributions!

--- 

## IMAP to JMAP Proxy Server

[![Test](https://github.com/stalwartlabs/imap-to-jmap/actions/workflows/test.yml/badge.svg)](https://github.com/stalwartlabs/imap-to-jmap/actions/workflows/test.yml)
[![Build](https://github.com/stalwartlabs/imap-to-jmap/actions/workflows/build.yml/badge.svg)](https://github.com/stalwartlabs/imap-to-jmap/actions/workflows/build.yml)
[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue.svg)](https://www.gnu.org/licenses/agpl-3.0)
[![](https://img.shields.io/discord/923615863037390889?label=Chat)](https://discord.gg/jVAuShSdNZ)
[![](https://img.shields.io/twitter/follow/stalwartlabs?style=flat)](https://twitter.com/stalwartlabs)

Stalwart IMAP is an open-source Internet Message Access Protocol server designed to be secure, fast, robust and scalable.
A JSON Meta Application Protocol (JMAP) backend such as [Stalwart JMAP](https://github.com/stalwartlabs/jmap-server) is required to use Stalwart IMAP (in other words, Stalwart
IMAP is an imap4-to-jmap proxy).

Key features:

- IMAP4 and ManageSieve server:
  - IMAP4rev2 ([RFC 9051](https://datatracker.ietf.org/doc/html/rfc9051)) full compliance.
  - IMAP4rev1 ([RFC 3501](https://datatracker.ietf.org/doc/html/rfc3501)) backwards compatible.
  - ManageSieve ([RFC 5804](https://datatracker.ietf.org/doc/html/rfc5804)) server with support for [all extensions](https://www.iana.org/assignments/sieve-extensions/sieve-extensions.xhtml).
- Support for multiple IMAP extensions:
  - Access Control Lists (ACL) ([RFC 4314](https://datatracker.ietf.org/doc/html/rfc4314))
  - Conditional Store and Quick Resynchronization ([RFC 7162](https://datatracker.ietf.org/doc/html/rfc7162))
  - SORT and THREAD ([RFC 5256](https://datatracker.ietf.org/doc/html/rfc5256))
  - Message Preview Generation ([RFC 8970](https://datatracker.ietf.org/doc/html/rfc8970))
  - And [many other extensions](https://stalw.art/imap/development/rfc/#imap4-extensions)...
- JMAP proxy features:
  - Proxies IMAP4 and ManageSieve requests to JMAP requests.
  - High-availability and fault-tolerance support when using a [Stalwart JMAP](https://github.com/stalwartlabs/jmap-server) backend.
  - Full support for [JMAP Core](https://datatracker.ietf.org/doc/html/rfc8620), [JMAP Mail](https://datatracker.ietf.org/doc/html/rfc8621) and [JMAP for Sieve Scripts](https://www.ietf.org/archive/id/draft-ietf-jmap-sieve-12.html).
- Secure:
  - OAuth 2.0 [authorization code](https://www.rfc-editor.org/rfc/rfc8628) and [device authorization](https://www.rfc-editor.org/rfc/rfc8628) flows.
  - Rate limiting.
  - Memory safe (thanks to Rust).

## Support

If you are having problems running Stalwart IMAP, you found a bug or just have a question,
do not hesitate to reach us on [Github Discussions](https://github.com/stalwartlabs/imap-to-jmap/discussions),
[Reddit](https://www.reddit.com/r/stalwartlabs) or [Discord](https://discord.gg/jVAuShSdNZ).
Additionally you may become a sponsor to obtain priority support from Stalwart Labs Ltd.


## Testing

### Base tests

The base tests perform protocol compliance tests as well as basic functionality testing on 
different functions across the Stalwart IMAP code base. 
To run the base test suite execute:

```bash
cargo test
```

### IMAP4 tests

The IMAP test suite performs a full server functionaly test including compliance to the IMAP4rev2/rev1
protocols and its extensions. To run these tests a blank Stalwart JMAP installation is required to be running at
``http://127.0.0.1:8080``.

To run the IMAP test suite execute:

```bash
cargo test imap_tests -- --ignored
```

### Third-party tests

Stalwart IMAP's protocol compliance may be also tested with Dovecot's ImapTest:

- Download [ImapTest](https://www.imapwiki.org/ImapTest/Installation).
- Start a blank Stalwart JMAP instance on ``http://127.0.0.1:8080``.
- Create a test account.
- Run the compliance tests as follows:
    ```
    ./imaptest host=<IMAP_HOSTNAME> port=<IMAP_PORT> \
            user=<JMAP_ACCOUNT> pass=<JMAP_ACCOUNT_SECRET> auth=100 \
            test=<PATH_TO_REPO>/src/tests/resources/imap-test/
    ```

Note: The tests distributed with ImapTest were slightly modified to support the
IMAP4rev2 specification.

### Stress tests

Stress testing Stalwart IMAP can be done with Dovecot's ImapTest:

- Download [ImapTest](https://www.imapwiki.org/ImapTest/Installation).
- Start a blank Stalwart JMAP instance on ``http://127.0.0.1:8080``.
- Create at least 3 test accounts, all using the same password. Store the account names in a file, one account per line.
- Run the stress tests as follows:
    ```
    ./imaptest host=<IMAP_HOSTNAME> port=<IMAP_PORT> \
            userfile=<PATH_TO_ACCOUNT_NAMES_FILE> \
            pass=<JMAP_ACCOUNT_SECRET> \
            mbox=<PATH_TO_TEST_MBOX> \
            auth=100
    ```

### Fuzz

To fuzz Stalwart IMAP server with `cargo-fuzz` execute:

```bash
 $ cargo +nightly fuzz run imap_server
```

## License

Licensed under the terms of the [GNU Affero General Public License](https://www.gnu.org/licenses/agpl-3.0.en.html) as published by
the Free Software Foundation, either version 3 of the License, or (at your option) any later version.
See [LICENSE](LICENSE) for more details.

You can be released from the requirements of the AGPLv3 license by purchasing
a commercial license. Please contact licensing@stalw.art for more details.
  
## Copyright

Copyright (C) 2020-2022, Stalwart Labs Ltd.


## Mailflare compatibility (this fork)

This branch targets [Mailflare](https://github.com/hieunc229/mailflare) 0.6.x while retaining the generic JMAP proxy mode. It uses a vendored `jmap-client` with the official `reqwest` crate because Stalwart's original reqwest fork is no longer available. The vendored dependency retains its Apache-2.0/MIT licenses.

Enable the compatibility behavior in the YAML configuration:

```yaml
mailflare: true
jmap-url: https://mail.example.com
jmap-trusted-hosts: mail.example.com
```

Or set `MAILFLARE=true`, `JMAP_URL` and `JMAP_TRUSTED_HOSTS` as environment variables. Authenticate IMAP with a **Mailflare app password**, not the account password. The account name is the email address.

Mailflare-specific behavior:

- A single role-less JMAP account node is flattened so its Inbox appears as IMAP `INBOX`.
- `APPEND` to Sent imports through Drafts and then files the message in Sent. If the filing result is uncertain, the draft is left recoverable rather than retried or deleted.
- Mailflare stores a message in exactly one folder. `COPY` is refused with `CANNOT`; use `MOVE`. No copy is reported unless the backend actually created one.
- `$deleted` is not persisted by Mailflare, so the proxy stores the IMAP Deleted marker in its local cache, keyed by account, folder and message. `EXPUNGE`, `UID EXPUNGE` and `CLOSE` revalidate folder membership before destroying only marked messages. Moving a message clears its source-folder marker.
- This is an IMAP bridge only. Configure the phone's outgoing SMTP separately (for example Resend on `smtp.resend.com:465`). It does not provide POP3.

### Docker

```sh
docker build -t imap-to-jmap:mailflare .
docker volume create imap-jmap-data
docker run -d --name imap-to-jmap \
  -p 127.0.0.1:1993:1993 \
  -e JMAP_URL=https://mail.example.com \
  -e JMAP_TRUSTED_HOSTS=mail.example.com \
  -e MAILFLARE=true \
  -e TLS_HOSTNAME=imap.example.com \
  -v imap-jmap-data:/data \
  imap-to-jmap:mailflare
```

The container listens with implicit TLS on port `1993`; plaintext IMAP is not enabled. If no certificate exists, the entrypoint creates a **self-signed** certificate in `/data/tls`. That is only suitable for an isolated/local test. Before exposing IMAP to phones, mount a certificate and private key trusted by those devices at `CERT_PATH` and `KEY_PATH`, protect the port with TLS and appropriate network controls, and use a dedicated app password per device. Publishing port 1993 on `127.0.0.1` does not make it reachable from a phone.

### Mailflare integration test

`tests/mailflare.py` exercises Sent filing, COPY rejection without source loss, MOVE, persisted Deleted markers, scoped expunge and CLOSE. Run it only against a disposable Mailflare instance and a loopback-only bridge:

```sh
python3 -I tests/mailflare.py /path/to/test-ca-or-cert.pem /path/to/app-password-file
```

The test expects the fixture account `pilot@example.test` and IMAP TLS at `127.0.0.1:1993`. It creates and deletes synthetic messages; do not point it at production.

## SMTP submission to Mailflare (this fork)

`smtp/` is a small SMTP submission server (implicit TLS) that hands each message to Mailflare over JMAP: `Email/import` into Drafts, then `EmailSubmission/set`. Mailflare sends it with its configured provider and files it in Sent. Phones use the same Mailflare app password for IMAP and SMTP.

- Authentication is required (`AUTH PLAIN`/`LOGIN` over TLS). `MAIL FROM` and the `From` header must be one of the account's JMAP identities.
- Every `To`/`Cc`/`Bcc` header address must be in the SMTP envelope. Envelope-only recipients are added as `Bcc`, which Mailflare delivers without exposing them. A visible `To` is required.
- A stable `Message-ID` is required. Receipts in `/data/submission` stop the same message from being sent twice on retry. If Mailflare does not confirm the send, the client gets a temporary error and that Message-ID stays blocked until you check the draft in Mailflare, so an uncertain send is never repeated automatically.
- With `SUBMISSION_RECEIPTS` set to the same directory, the IMAP bridge acknowledges a client's Sent upload of a message it already submitted (and still in Sent) instead of storing a second copy.
- Limits: 10 MB per message (Mailflare's JMAP upload limit), 50 recipients, ASCII addresses only (no SMTPUTF8).

Build and run (shares the IMAP data volume for TLS and receipts):

```sh
docker build -f smtp/Dockerfile -t mailflare-smtp:local .
docker run -d -p 465:1465 -e JMAP_URL=https://mail.example.com \
  -e SMTP_CERT=/data/tls/smtp.crt -e SMTP_KEY=/data/tls/smtp.key \
  -v imap-jmap-data:/data mailflare-smtp:local
```

Tests: `node --test tests/submission.cjs` (inside the Mailflare image, which provides `smtp-server` and `better-sqlite3`) and `tests/smtp-integration.py` against a disposable Mailflare and a local SMTP sink only.
