//! Messages of the system for a program in a window: those that somebody can click or answer.

use mosaic_interp::platform::{Answer, Chosen, OperationId};
use mosaic_shell::{Notification, NotificationEvent, RequestId, Shell};
use mosaic_tools::run::system::messages::{Message, Tells, Which};

/// Those that the system has, or will have in a moment.
#[derive(Default)]
pub struct Messages(Vec<(RequestId, Message)>);

/// What the program has to know about one.
pub struct Told {
    /// Somebody has clicked it, and wants to see this place. It is empty for a message that leads nowhere.
    pub opens: Option<String>,
    pub answer: Option<(OperationId, Answer)>,
}

impl Messages {
    pub fn show(&mut self, cx: &mut Shell, message: Message) {
        let request = cx.show_notification(Notification {
            title: message.title.clone(),
            text: message.text.clone(),
            actions: message.buttons.clone(),
            place: message.to.clone(),
        });
        self.0.push((request, message));
    }

    pub fn take_back(&mut self, cx: &mut Shell, which: &Which) {
        self.0.retain(|(request, message)| {
            let is_it = match which {
                Which::Named(name) => message.id == *name,
                Which::Of(id) => message.tells == Tells::Chosen(*id),
            };
            if is_it {
                cx.withdraw_notification(*request);
            }
            !is_it
        });
    }

    /// Another program is shown, which knows nothing of these.
    pub fn clear(&mut self, cx: &mut Shell) {
        for (request, _) in self.0.drain(..) {
            cx.withdraw_notification(request);
        }
    }

    /// None if it isn't one of these.
    pub fn heard(&mut self, request: RequestId, event: NotificationEvent) -> Option<Told> {
        let at = self.0.iter().position(|(other, _)| *other == request)?;
        if event == NotificationEvent::Shown {
            let message = &mut self.0[at].1;
            let mut answer = None;
            if let Tells::Shown(_) = message.tells {
                answer = message.answer(true, Chosen::Opened);
                message.tells = Tells::Nothing;
            }
            return Some(Told {
                opens: None,
                answer,
            });
        }
        let message = self.0.swap_remove(at).1;
        let chosen = match event {
            NotificationEvent::Clicked => Chosen::Opened,
            NotificationEvent::Action(place) => {
                u8::try_from(place).map_or(Chosen::Opened, Chosen::Button)
            }
            NotificationEvent::Closed => Chosen::Closed,
            _ => Chosen::Refused,
        };
        let is_shown = chosen != Chosen::Refused;
        Some(Told {
            answer: message.answer(is_shown, chosen),
            opens: (chosen == Chosen::Opened).then_some(message.to),
        })
    }
}
