//! Starting other programs, such as ffmpeg, beside the server.

use tokio::process::Command;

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
}
