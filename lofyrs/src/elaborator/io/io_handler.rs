use crate::io_setup::setup_rusty_line;

pub trait IoHandler {
    fn read_line(&mut self, prompt: &str) -> Option<String>;
    fn write_line(&mut self, line: &str);
}

pub struct StdIoHandler {}

impl IoHandler for StdIoHandler {
    fn read_line(&mut self, prompt: &str) -> Option<String> {
        let mut rl = setup_rusty_line();
        match rl.readline(prompt) {
            Ok(str) => Some(str),
            Err(err) => {
                println!("{}", err);
                None
            },
        }
    }

    fn write_line(&mut self, line: &str) {
        println!("{}", line)
    }
}