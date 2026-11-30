use std::borrow::Cow::{self, Owned};

use rustyline::{Cmd, Completer, Editor, EventHandler, Helper, Hinter, KeyCode, KeyEvent, Modifiers, Validator, highlight::Highlighter, history::{DefaultHistory, FileHistory}};


/// Colors the prompt. The ANSI codes are added by the highlighter rather than
/// being part of the prompt, so rustyline measures the prompt width correctly.
#[derive(Completer, Helper, Hinter, Validator)]
pub struct PromptHelper;

impl Highlighter for PromptHelper {
    fn highlight_prompt<'b, 's: 'b, 'p: 'b>(&'s self, prompt: &'p str, _default: bool) -> Cow<'b, str> {
        Owned(format!("\x1b[1;36m{prompt}\x1b[0m"))
    }
}

pub fn setup_rusty_line() -> Editor<PromptHelper, FileHistory> {
    let mut rl = Editor::<PromptHelper, DefaultHistory>::new().unwrap();
    rl.set_helper(Some(PromptHelper));
    rl.bind_sequence(
        KeyEvent(KeyCode::Enter, Modifiers::ALT),
        EventHandler::Simple(Cmd::Newline),
    );
    rl
}