//! A question with a few answers: the arrows and the Enter, or the number of one of them.
use std::io::{self, IsTerminal, Write};

use colorize::AnsiColor;

pub enum Answer {
    Chosen(usize),
    /// Esc, `q` or Ctrl+C.
    Cancelled,
    /// A script, a pipe: there is nobody to ask.
    Nobody,
}

pub fn choose(title: &str, options: &[String], first: usize) -> Answer {
    if options.is_empty() || !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Answer::Nobody;
    }
    let first = first.min(options.len() - 1);
    println!("{} {}", "?".cyan().bold(), title.to_string().bold());
    #[cfg(unix)]
    if let Some(answer) = arrows(options, first) {
        return answer;
    }
    numbers(options, first)
}

fn line(options: &[String], i: usize, at: usize) -> String {
    let text = options[i].clone();
    if i == at { format!("{} {}", "❯".cyan().bold(), text.cyan().bold()) } else { format!("  {text}") }
}

/// For a terminal that can't give one key at a time.
fn numbers(options: &[String], first: usize) -> Answer {
    for (i, option) in options.iter().enumerate() {
        println!("  {} {option}", format!("{}.", i + 1).grey());
    }
    loop {
        print!("  {} ", format!("1-{} [{}]:", options.len(), first + 1).grey());
        let _ = io::stdout().flush();
        let mut text = String::new();
        match io::stdin().read_line(&mut text) {
            Ok(0) | Err(_) => return Answer::Cancelled,
            Ok(_) => {}
        }
        match text.trim() {
            "" => return Answer::Chosen(first),
            "q" => return Answer::Cancelled,
            text => if let Some(i) = text.parse::<usize>().ok().filter(|i| (1..=options.len()).contains(i)) {
                return Answer::Chosen(i - 1);
            }
        }
    }
}

#[cfg(unix)]
struct Raw(libc::termios);

#[cfg(unix)]
impl Raw {
    fn start() -> Option<Self> {
        unsafe {
            let mut was: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(0, &mut was) != 0 {
                return None;
            }
            let mut now = was;
            // the Ctrl+C is a key too: if not, the terminal would stay like this after it
            now.c_lflag &= !(libc::ICANON | libc::ECHO | libc::ISIG);
            now.c_cc[libc::VMIN] = 1;
            now.c_cc[libc::VTIME] = 0;
            (libc::tcsetattr(0, libc::TCSANOW, &now) == 0).then_some(Raw(was))
        }
    }
}

#[cfg(unix)]
impl Drop for Raw {
    fn drop(&mut self) {
        unsafe { libc::tcsetattr(0, libc::TCSANOW, &self.0) };
        print!("\x1b[?25h");
        let _ = io::stdout().flush();
    }
}

#[cfg(unix)]
fn arrows(options: &[String], first: usize) -> Option<Answer> {
    // `dumb`: it writes the codes instead of doing them
    if std::env::var("TERM").is_ok_and(|t| t == "dumb") {
        return None;
    }
    let _raw = Raw::start()?;
    let count = options.len();
    let mut at = first;
    print!("\x1b[?25l");
    for i in 0..count {
        println!("{}", line(options, i, at));
    }
    let answer = loop {
        let _ = io::stdout().flush();
        let mut keys = [0u8; 16];
        let n = unsafe { libc::read(0, keys.as_mut_ptr().cast(), keys.len()) };
        if n <= 0 {
            break Answer::Cancelled;
        }
        let keys = &keys[..n as usize];
        match keys {
            [0x1b, b'[' | b'O', b'A', ..] | [b'k', ..] => at = (at + count - 1) % count,
            [0x1b, b'[' | b'O', b'B', ..] | [b'j' | b'\t', ..] => at = (at + 1) % count,
            [b'\r' | b'\n', ..] => break Answer::Chosen(at),
            [3 | 4 | b'q', ..] | [0x1b] => break Answer::Cancelled,
            [key @ b'1'..=b'9', ..] if ((key - b'1') as usize) < count => break Answer::Chosen((key - b'1') as usize),
            _ => continue,
        }
        print!("\x1b[{count}A");
        for i in 0..count {
            println!("\x1b[2K{}", line(options, i, at));
        }
    };
    // the list goes away, and what was chosen stays
    print!("\x1b[{count}A\x1b[J");
    if let Answer::Chosen(i) = answer {
        println!("  {}", options[i].clone().cyan());
    }
    Some(answer)
}
