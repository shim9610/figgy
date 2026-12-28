//! `figgy-dxil`: compile a figgy DX12 shader source file into a DXIL pack
//! (#975).
//!
//! ```text
//! figgy-dxil build <sources> -o <pack> [--dxc <path>] [--jobs <n>]
//! ```
//!
//! `<sources>` is what `figgy_renderer::dxil_sources` returned. Every stage
//! is compiled with DXC (`--dxc`, default `dxc` on the `PATH`; the Windows
//! and Linux builds both work) for shader model 6.0 with the flags wgpu-hal
//! uses, reflection and debug data stripped. A stage DXC refuses is left
//! out of the pack and reported; the renderer compiles it as usual. The
//! file formats are described in `crates/renderer/DXIL_PACK.md`.

mod format;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Args {
    sources: PathBuf,
    output: PathBuf,
    dxc: PathBuf,
    jobs: usize,
}

const USAGE: &str = "usage: figgy-dxil build <sources> -o <pack> [--dxc <path>] [--jobs <n>]";

fn parse_args() -> Result<Args, String> {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some("build".as_ref()) {
        return Err(USAGE.into());
    }
    let mut sources = None;
    let mut output = None;
    let mut dxc = PathBuf::from("dxc");
    let mut jobs = std::thread::available_parallelism().map_or(1, |n| n.get());
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("{arg:?} needs a value\n{USAGE}"))
        };
        match arg.to_str() {
            Some("-o" | "--output") => output = Some(PathBuf::from(value()?)),
            Some("--dxc") => dxc = PathBuf::from(value()?),
            Some("--jobs" | "-j") => {
                jobs = value()?
                    .to_str()
                    .and_then(|v| v.parse().ok())
                    .filter(|&n| n > 0)
                    .ok_or("--jobs takes a positive number")?
            }
            _ if sources.is_none() => sources = Some(PathBuf::from(arg)),
            _ => return Err(format!("unexpected argument {arg:?}\n{USAGE}")),
        }
    }
    Ok(Args {
        sources: sources.ok_or(USAGE)?,
        output: output.ok_or(USAGE)?,
        dxc,
        jobs,
    })
}

/// DXC's version line, recorded in the pack.
fn dxc_version(dxc: &Path) -> Result<String, String> {
    let out = Command::new(dxc)
        .arg("--version")
        .output()
        .map_err(|e| format!("cannot run {}: {e}", dxc.display()))?;
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text.lines().next().unwrap_or("unknown").trim().to_owned())
}

/// A stage's index and its DXIL, or why DXC refused it.
type Compiled = (usize, Result<Vec<u8>, String>);

/// Compile one stage with DXC, or say why not.
fn compile(
    dxc: &Path,
    dir: &Path,
    index: usize,
    stage: &format::SourceStage,
) -> Result<Vec<u8>, String> {
    let input = dir.join(format!("s{index}.hlsl"));
    let output = dir.join(format!("s{index}.dxil"));
    std::fs::write(&input, &stage.hlsl).map_err(|e| e.to_string())?;
    let profile = format!("{}_{}", stage.kind.profile(), format::SHADER_MODEL_DXC);
    // wgpu-hal's arguments (`compile_dxc`): HLSL 2018, no warnings,
    // strictness, default optimization; reflection and debug data are
    // not needed at run time.
    let out = Command::new(dxc)
        .args([
            "-T",
            &profile,
            "-E",
            &stage.entry,
            "-HV",
            "2018",
            "-no-warnings",
            "-Ges",
        ])
        .args(["-Qstrip_reflect", "-Qstrip_debug", "-Fo"])
        .arg(&output)
        .arg(&input)
        .output()
        .map_err(|e| format!("cannot run {}: {e}", dxc.display()))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    let blob = std::fs::read(&output).map_err(|e| e.to_string())?;
    // D3D12 refuses DXIL without the validator's signature, which DXC adds
    // only when it finds dxil.dll (libdxil.so) beside it.
    match blob.get(..20) {
        Some([b'D', b'X', b'B', b'C', digest @ ..]) if digest.iter().any(|&b| b != 0) => Ok(blob),
        _ => Err(format!(
            "{} wrote unsigned DXIL: put dxil.dll (libdxil.so) beside it",
            dxc.display()
        )),
    }
}

fn run(args: Args) -> Result<(), String> {
    let file = std::fs::read(&args.sources)
        .map_err(|e| format!("cannot read {}: {e}", args.sources.display()))?;
    let sources = format::read_sources(&file)?;
    let dxc = dxc_version(&args.dxc)?;
    let dir = std::env::temp_dir().join(format!("figgy-dxil-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let next = AtomicUsize::new(0);
    let started = std::time::Instant::now();
    // Each worker takes the next stage and returns what it compiled; the
    // results meet only after the workers end.
    let results: Result<Vec<Compiled>, String> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..args.jobs.min(sources.stages.len()).max(1))
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(stage) = sources.stages.get(i) else {
                            return done;
                        };
                        done.push((i, compile(&args.dxc, &dir, i, stage)));
                    }
                })
            })
            .collect();
        let mut results = Vec::new();
        for worker in workers {
            match worker.join() {
                Ok(done) => results.extend(done),
                Err(_) => return Err("a compile worker failed".to_owned()),
            }
        }
        Ok(results)
    });
    // The HLSL and DXIL files of every stage are in this one directory;
    // it goes also when a worker failed.
    if let Err(e) = std::fs::remove_dir_all(&dir) {
        eprintln!("figgy-dxil: could not remove {}: {e}", dir.display());
    }
    let results = results?;
    let mut blobs = Vec::with_capacity(results.len());
    let mut failed = 0;
    for (i, result) in results {
        let stage = &sources.stages[i];
        match result {
            Ok(blob) => blobs.push((stage.key, stage.wgsl, stage.kind, blob)),
            Err(why) => {
                failed += 1;
                eprintln!("figgy-dxil: {} left out: {why}", stage.entry);
            }
        }
    }
    let pack = format::write_pack(&sources.header, &dxc, blobs);
    std::fs::write(&args.output, &pack)
        .map_err(|e| format!("cannot write {}: {e}", args.output.display()))?;
    eprintln!(
        "figgy-dxil: {} of {} stages, {} bytes, {:.1} s ({dxc})",
        sources.stages.len() - failed,
        sources.stages.len(),
        pack.len(),
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

fn main() -> ExitCode {
    match parse_args().and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("figgy-dxil: {message}");
            ExitCode::FAILURE
        }
    }
}
