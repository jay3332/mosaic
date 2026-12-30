//! What the system keeps for `std/core/secrets.mos`.

use super::Intrinsic::Later;
use super::{Table, Wait};
use crate::platform::{Answer, Request, SecretAsk, SecretTold};
use crate::{Cx, Trap, Value};

pub(super) const TABLE: &Table = &[
    ("vault.get", Later(|_, a| Ok(wait(&a[0], SecretAsk::Get)))),
    (
        "vault.remove",
        Later(|_, a| Ok(wait(&a[0], SecretAsk::Remove))),
    ),
    (
        "vault.set",
        Later(|cx, a| {
            let text = a[1].as_str().to_string();
            // Also if it can't be kept: the program still has it.
            cx.runtime.keep_secret(&text);
            Ok(wait(&a[0], SecretAsk::Set(text)))
        }),
    ),
];

fn wait(name: &Value, ask: SecretAsk) -> Wait {
    Wait::Operation(Request::Secret(name.as_str().clone(), ask), told)
}

/// `Told` is `what` and `text`.
fn told(cx: &mut Cx<'_>, answer: Answer) -> Result<Value, Trap> {
    let (what, text) = match answer {
        Answer::Secret(SecretTold::Done) => (0, String::new()),
        Answer::Secret(SecretTold::Text(text)) => {
            cx.runtime.keep_secret(&text);
            (1, text)
        }
        Answer::Secret(SecretTold::Nothing) => (2, String::new()),
        Answer::Secret(SecretTold::Unsupported) => (3, String::new()),
        Answer::Secret(SecretTold::Locked) => (4, String::new()),
        Answer::Secret(SecretTold::Refused) => (5, String::new()),
        Answer::Secret(SecretTold::Failed(why)) => (6, why),
        other => panic!("the platform gave {other:?} for a secret"),
    };
    Ok(Value::structure([Value::case(what, []), text.into()]))
}
