use anyhow::{Context as _, bail};
use app::{Control, KEYMAP};
use cli::{Options, Script, fuzz};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::ExitCode,
};

const USAGE: &str = "\
dj run [--gpu] [--golden|--bless] SCRIPT...   run scripts and save what they saw and heard
dj run [--gpu] -                              run lines from standard input as they arrive
dj fuzz SEED STEPS                            use the interface at random
dj map                                        list every control and key";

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
        ["run", rest @ ..] => {
            let (flags, scripts): (Vec<&str>, Vec<&str>) = rest
                .iter()
                .copied()
                .partition(|word| word.starts_with("--"));
            let (mut gpu, mut golden) = (false, None);
            for flag in flags {
                match flag {
                    "--gpu" => gpu = true,
                    "--golden" => golden = Some(false),
                    "--bless" => golden = Some(true),
                    _ => bail!("unknown option {flag}\n{USAGE}"),
                }
            }
            match scripts.as_slice() {
                [] => bail!("{USAGE}"),
                ["-"] => interactive(gpu),
                _ => scripts
                    .into_iter()
                    .try_for_each(|path| run(Path::new(path), gpu, golden)),
            }
        }
        ["fuzz", seed, steps] => fuzz(
            options(&format!("fuzz-{seed}"), false),
            seed.parse()?,
            steps.parse()?,
        ),
        ["map"] => {
            for control in Control::all() {
                println!("control {control}");
            }
            println!("control row.N");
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

fn options(name: &str, gpu: bool) -> Options {
    let output = PathBuf::from("target/dj").join(name);
    Options { output, gpu }
}

fn run(path: &Path, gpu: bool, golden: Option<bool>) -> anyhow::Result<()> {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let source = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let golden = golden.map(|bless| (path.with_extension("golden"), bless));
    Script::new(options(&name, gpu), golden)?.run(&path.to_string_lossy(), &source)?;
    println!("ok {name}");
    Ok(())
}

fn interactive(gpu: bool) -> anyhow::Result<()> {
    let mut script = Script::new(options("interactive", gpu), None)?;
    for line in io::stdin().lines() {
        match script.line(&line?) {
            Ok(()) => println!("ok"),
            Err(error) => println!("error: {error:#}"),
        }
    }
    script.session().save_recordings()
}
