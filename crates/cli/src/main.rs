use app::{CHORDS, Control, KEYMAP, Parser};
use cli::{Script, bench, compare, fuzz, run_all};
use std::{
    env, io,
    path::{Path, PathBuf},
    process::ExitCode,
};

const OUTPUT: &str = "target/dj";

const USAGE: &str = "\
dj run SCRIPT...     run scripts, saving what they saw and heard in target/dj
dj check SCRIPT...   the same, comparing screenshots with the approved ones
dj bless SCRIPT...   the same, approving the screenshots
dj repl              run lines from standard input as they arrive
dj fuzz SEED STEPS   use the interface at random
dj mix MIX FOLDER [RECORDING START]
                     perform a mix with real music, saving what was heard in target/dj/mix, and
                     compare it with a recording of the same mix that begins at START
dj bench             time what matters
dj map               list every control and key";

fn main() -> ExitCode {
    let arguments = env::args().skip(1).collect::<Vec<_>>();
    let words = arguments.iter().map(String::as_str).collect::<Vec<_>>();
    match command(&words) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error:?}");
            ExitCode::FAILURE
        }
    }
}

fn command(words: &[&str]) -> anyhow::Result<()> {
    match words {
        ["run", scripts @ ..] => run_all(scripts, OUTPUT.as_ref(), None),
        ["check", scripts @ ..] => run_all(scripts, OUTPUT.as_ref(), Some(false)),
        ["bless", scripts @ ..] => run_all(scripts, OUTPUT.as_ref(), Some(true)),
        ["repl"] => repl(),
        ["fuzz", seed, steps] => {
            let output = output(&format!("fuzz-{seed}"));
            fuzz(output, seed.parse()?, steps.parse()?)
        }
        ["mix", mix, folder, recording @ ..] => {
            let mut script = Script::new(output("mix"), None)?;
            script.line(&format!("folder {folder}"))?;
            script.line(&format!("perform {mix}"))?;
            script.session_mut().finish_performing(true)?;
            script.session().save_recordings()?;
            match recording {
                [] => Ok(()),
                [recording, start] => {
                    let ours = script.session().output().join("main.wav");
                    print!("{}", compare(&ours, recording.as_ref(), start.parse()?)?);
                    Ok(())
                }
                _ => anyhow::bail!("{USAGE}"),
            }
        }
        ["bench"] => bench(output("bench")),
        ["map"] => {
            for control in Control::all() {
                println!("control {control}");
            }
            println!("control row.N\ncontrol line.N\ncontrol choice.N");
            for (key, action) in KEYMAP {
                println!("key {key:6} {action:?}");
            }
            for (held, key, action) in CHORDS {
                println!("press {held}, key {key} {action:?}");
            }
            Ok(())
        }
        _ => {
            println!(
                "{USAGE}\n\nMixes, and scripts:\n{}\n\nOnly scripts:\n{}",
                Parser::LANGUAGE,
                Script::LANGUAGE
            );
            Ok(())
        }
    }
}

fn output(name: &str) -> PathBuf {
    Path::new(OUTPUT).join(name)
}

fn repl() -> anyhow::Result<()> {
    let mut script = Script::new(output("repl"), None)?;
    for line in io::stdin().lines() {
        match script.line(&line?) {
            Ok(()) => println!("ok"),
            Err(error) => println!("error: {error:#}"),
        }
    }
    script.session().save_recordings()
}
