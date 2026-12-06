//! Pairing that proves who's who (#2141): SPAKE2 over the code one MDM shows and the other
//! types, with both certificates' fingerprints bound into the key confirmation.
//!
//! The code never crosses the network. Each side derives the same key only if it used the same
//! code; each then proves it holds that key with an HMAC over the whole exchange, which names the
//! certificate the receiver serves and the one the sender saw (and the sender's own). So:
//!
//! * someone on the network who doesn't know the code gets one guess per try, and the tries are
//!   limited as for a typed code (`pairing.rs`): no guessing offline from what was sent;
//! * someone relaying the exchange between the two shows the sender its own certificate, not the
//!   receiver's: the receiver's proof names the real one, so the sender refuses it and pins
//!   nothing; the code learned nothing either.
//!
//! The sender pins the certificate it saw once the receiver's proof checks out. The same code
//! runs on a phone (the Android app) and on a computer.

use aws_lc_rs::hmac;

/// The receiver's role in SPAKE2 (`B`) and the sender's (`A`), as identities in the exchange.
const SENDER: &[u8] = b"mdm-send-to-device sender";
const RECEIVER: &[u8] = b"mdm-send-to-device receiver";
/// The version of this exchange, in its transcript.
const VERSION: &[u8] = b"mdm-pair-v1";

/// The code as both sides use it: its digits only ("1234 5678" and "12345678" are one code).
pub fn code_digits(code: &str) -> String {
    code.chars().filter(char::is_ascii_digit).collect()
}

/// The sender's half: its message to send, and what finishes the exchange.
pub struct Sender {
    state: spake2::Spake2<spake2::Ed25519Group>,
    msg: Vec<u8>,
}

impl Sender {
    pub fn start(code: &str) -> Sender {
        let (state, msg) = spake2::Spake2::<spake2::Ed25519Group>::start_a(
            &spake2::Password::new(code_digits(code).as_bytes()),
            &spake2::Identity::new(SENDER),
            &spake2::Identity::new(RECEIVER),
        );
        Sender { state, msg }
    }

    pub fn msg(&self) -> &[u8] {
        &self.msg
    }

    /// The key, from the receiver's message: None when the message isn't one.
    pub fn finish(self, theirs: &[u8]) -> Option<Key> {
        let mine = self.msg;
        let key = self.state.finish(theirs).ok()?;
        Some(Key {
            key,
            sender_msg: mine,
            receiver_msg: theirs.to_vec(),
        })
    }
}

/// The receiver's half, from the sender's message: its own message and the key.
pub fn receive(code: &str, sender_msg: &[u8]) -> Option<(Vec<u8>, Key)> {
    let (state, msg) = spake2::Spake2::<spake2::Ed25519Group>::start_b(
        &spake2::Password::new(code_digits(code).as_bytes()),
        &spake2::Identity::new(SENDER),
        &spake2::Identity::new(RECEIVER),
    );
    let key = state.finish(sender_msg).ok()?;
    Some((
        msg.clone(),
        Key {
            key,
            sender_msg: sender_msg.to_vec(),
            receiver_msg: msg,
        },
    ))
}

/// The key both sides derived, and the exchange it came from.
pub struct Key {
    key: Vec<u8>,
    sender_msg: Vec<u8>,
    receiver_msg: Vec<u8>,
}

/// Who proves holding the key.
#[derive(Clone, Copy)]
pub enum Role {
    Sender,
    Receiver,
}

impl Key {
    /// The proof `role` gives: an HMAC-SHA256, under the key, of the role and the transcript:
    /// both messages, the receiver's certificate (as the receiver serves it, or as the sender
    /// saw it) and the sender's own, each as lowercase hex without colons.
    pub fn proof(&self, role: Role, receiver_fp: &str, sender_fp: &str) -> Vec<u8> {
        let k = hmac::Key::new(hmac::HMAC_SHA256, &self.key);
        let mut ctx = hmac::Context::with_key(&k);
        let role: &[u8] = match role {
            Role::Sender => SENDER,
            Role::Receiver => RECEIVER,
        };
        for part in [
            VERSION,
            role,
            &self.sender_msg,
            &self.receiver_msg,
            receiver_fp.as_bytes(),
            sender_fp.as_bytes(),
        ] {
            // Each part with its length: no two transcripts read alike.
            ctx.update(&(part.len() as u64).to_be_bytes());
            ctx.update(part);
        }
        ctx.sign().as_ref().to_vec()
    }

    /// Whether `given` is `role`'s proof (compared in constant time).
    pub fn verify(&self, role: Role, receiver_fp: &str, sender_fp: &str, given: &[u8]) -> bool {
        let want = self.proof(role, receiver_fp, sender_fp);
        want.len() == given.len()
            && want
                .iter()
                .zip(given)
                .fold(0u8, |acc, (x, y)| acc | (x ^ y))
                == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RFP: &str = "aa";
    const SFP: &str = "bb";

    #[test]
    fn the_same_code_gives_the_same_key_and_proofs() {
        let sender = Sender::start("1234 5678");
        let (reply, rkey) = receive("12345678", sender.msg()).unwrap();
        let skey = sender.finish(&reply).unwrap();
        let p = rkey.proof(Role::Receiver, RFP, SFP);
        assert!(skey.verify(Role::Receiver, RFP, SFP, &p));
        let p = skey.proof(Role::Sender, RFP, SFP);
        assert!(rkey.verify(Role::Sender, RFP, SFP, &p));
        // A proof isn't the other role's.
        assert!(!rkey.verify(Role::Receiver, RFP, SFP, &p));
    }

    #[test]
    fn a_wrong_code_or_another_certificate_fails() {
        let sender = Sender::start("12345678");
        let (reply, rkey) = receive("12345679", sender.msg()).unwrap();
        let skey = sender.finish(&reply).unwrap();
        let p = rkey.proof(Role::Receiver, RFP, SFP);
        assert!(!skey.verify(Role::Receiver, RFP, SFP, &p), "wrong code");
        // The right code, but the sender saw another certificate (a relay's).
        let sender = Sender::start("12345678");
        let (reply, rkey) = receive("12345678", sender.msg()).unwrap();
        let skey = sender.finish(&reply).unwrap();
        let p = rkey.proof(Role::Receiver, RFP, SFP);
        assert!(
            !skey.verify(Role::Receiver, "cc", SFP, &p),
            "another certificate"
        );
        assert!(
            !skey.verify(Role::Receiver, RFP, "dd", &p),
            "another sender"
        );
    }
}
