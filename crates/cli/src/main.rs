use anyhow::Context as _;
use app::{Control, KEYMAP};
use cli::{Script, bench, fuzz};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::ExitCode,
};

const USAGE: &str = "\
dj run SCRIPT...     run scripts, saving what they saw and heard in target/dj
dj check SCRIPT...   the same, comparing screenshots with the approved ones
dj bless SCRIPT...   the same, approving the screenshots
dj repl              run lines from standard input as they arrive
dj fuzz SEED STEPS   use the interface at random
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
        ["run", scripts @ ..] => run(scripts, None),
        ["check", scripts @ ..] => run(scripts, Some(false)),
        ["bless", scripts @ ..] => run(scripts, Some(true)),
        ["repl"] => repl(),
        ["fuzz", seed, steps] => {
            let output = output(&format!("fuzz-{seed}"));
            fuzz(output, seed.parse()?, steps.parse()?)
        }
        ["bench"] => bench(output("bench")),
        ["map"] => {
            for control in Control::all() {
                println!("control {control}");
            }
            println!("control row.N\ncontrol choice.N");
            for (key, action) in KEYMAP {
                println!("key {key:6} {action:?}");
            }
            Ok(())
        }
        _ => {
            println!("{USAGE}\n\nScripts:\n{}", Script::LANGUAGE);
            Ok(())
        }
    }
}

fn output(name: &str) -> PathBuf {
    Path::new("target/dj").join(name)
}

fn run(scripts: &[&str], golden: Option<bool>) -> anyhow::Result<()> {
    for path in scripts.iter().map(Path::new) {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let source =
            fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let golden = golden.map(|bless| (path.with_extension("golden"), bless));
        Script::new(output(&name), golden)?.run(&path.to_string_lossy(), &source)?;
        println!("ok {name}");
    }
    Ok(())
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
