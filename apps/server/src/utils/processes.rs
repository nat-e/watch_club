//! Running other programs, such as ffmpeg, beside the server.

use std::collections::VecDeque;

use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::{ChildStderr, Command},
};

/// The lines of a program's errors that are worth logging
const ERROR_LINES: usize = 10;

/// Returns the command that runs the program at the lowest priority, for background work: the
/// server and its streams go first, for the processor and, on Linux, for the disks.
///
/// The process it starts is the program itself, so killing it stops the program.
pub(crate) fn lowest_priority_command(program: &str) -> Command {
    // `ionice` and `nice` each replace themselves with what they run. Only Linux has `ionice`, whose
    // class 3 reads the disks when nothing else does. With `-t`, the program still runs on a host
    // that refuses the class
    let mut command = if cfg!(target_os = "linux") {
        let mut ionice = Command::new("ionice");
        ionice.args(["-c", "3", "-t", "nice"]);
        ionice
    } else {
        Command::new("nice")
    };
    command.args(["-n", "19", program]);
    command
}

/// Returns the last lines the program wrote about its errors, once it ended.
///
/// It reads them all, whatever they hold, such as a path that isn't valid UTF-8: a program stops
/// when nothing reads what it writes.
pub(crate) async fn last_error_lines(errors: ChildStderr) -> String {
    let mut lines = BufReader::new(errors).split(b'\n');
    let mut last: VecDeque<Vec<u8>> = VecDeque::with_capacity(ERROR_LINES + 1);
    while let Ok(Some(line)) = lines.next_segment().await {
        last.push_back(line);
        if last.len() > ERROR_LINES {
            last.pop_front();
        }
    }

    let last: Vec<_> = last
        .iter()
        .map(|line| String::from_utf8_lossy(line))
        .collect();
    last.join("; ")
}

#[cfg(test)]
mod tests {
    use std::process::Stdio;

    use super::*;

    /// Runs the shell script at the lowest priority. Returns the ID of the process started, and the
    /// lines the script writes.
    async fn run_script(script: &str) -> (u32, Vec<String>) {
        let shell = lowest_priority_command("sh")
            .args(["-c", script])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let process_id = shell.id().unwrap();

        let output = shell.wait_with_output().await.unwrap();
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        (process_id, text.lines().map(str::to_owned).collect())
    }

    #[tokio::test]
    async fn runs_the_program_after_all_others() {
        let (_, niceness) = run_script("ps -o nice= -p $$").await;
        assert_eq!(niceness[0].trim(), "19");

        if cfg!(target_os = "linux") {
            let (_, disk_class) = run_script("ionice -p $$").await;
            assert_eq!(disk_class, ["idle"]);
        }
    }

    #[tokio::test]
    async fn starts_the_program_itself_so_that_killing_it_stops_the_program() {
        let (process_id, script_process_id) = run_script("echo $$").await;
        assert_eq!(script_process_id, [process_id.to_string()]);
    }

    #[tokio::test]
    async fn returns_the_last_error_lines_even_after_one_that_isnt_text() {
        let mut shell = Command::new("sh")
            .args(["-c", r"printf 'bad \377 name\n' >&2; seq 1 9 >&2"])
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();

        let errors = last_error_lines(shell.stderr.take().unwrap()).await;

        assert_eq!(errors, "bad \u{FFFD} name; 1; 2; 3; 4; 5; 6; 7; 8; 9");
        assert!(shell.wait().await.unwrap().success());
    }
}
