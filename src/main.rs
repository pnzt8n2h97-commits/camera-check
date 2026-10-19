//! camera-check: quick tether check. Is the camera visible over USB, and how
//! fast is the link the cable negotiated?
//!
//!   camera-check            one-time check
//!   camera-check --watch    live connect/disconnect events (wiggle the cable)
//!   camera-check --all      list every USB device, not just cameras
//!
//! Zero dependencies: it asks the OS (system_profiler on macOS, sysfs on
//! Linux, PowerShell on Windows). Link speed is what the camera, cable and
//! port agreed on; it is not a measured transfer.

use std::collections::BTreeSet;
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Dev {
    vid: u16,
    pid: u16,
    name: String,
    /// Negotiated link speed in megabits per second, when the OS reports it.
    mbps: Option<u32>,
}

const VENDORS: &[(u16, &str)] = &[
    (0x04A9, "Canon"),
    (0x04B0, "Nikon"),
    (0x054C, "Sony"),
    (0x04CB, "Fujifilm"),
    (0x04DA, "Panasonic"),
    (0x07B4, "Olympus / OM System"),
    (0x0A17, "Pentax / Ricoh"),
    (0x1A98, "Leica"),
    (0x2672, "GoPro"),
    (0x2CA3, "DJI"),
    (0x2B1F, "Phase One"),
];

const CAMERA_WORDS: &[&str] = &[
    "camera", "eos", "ptp", "dslr", "alpha", "powershot", "lumix", "gfx", "nikon", "canon",
    "fujifilm", "olympus", "hasselblad",
];
const NOT_CAMERA_WORDS: &[&str] = &[
    "hub", "bluetooth", "controller", "keyboard", "mouse", "receiver", "headset", "audio",
];

fn vendor(vid: u16) -> Option<&'static str> {
    VENDORS.iter().find(|(v, _)| *v == vid).map(|(_, n)| *n)
}

fn is_camera(d: &Dev) -> bool {
    let name = d.name.to_lowercase();
    if NOT_CAMERA_WORDS.iter().any(|w| name.contains(w)) {
        return false;
    }
    vendor(d.vid).is_some() || CAMERA_WORDS.iter().any(|w| name.contains(w))
}

fn label(d: &Dev) -> String {
    match vendor(d.vid) {
        Some(v) => format!("{}  [{:04x}:{:04x}]  ({})", d.name, d.vid, d.pid, v),
        None => format!("{}  [{:04x}:{:04x}]", d.name, d.vid, d.pid),
    }
}

// ---------- megapixels (USB does not report them, so: built-in list) ----------

/// (vendor id, normalized names the camera reports over USB, display name, megapixels)
type Spec = (u16, &'static [&'static str], &'static str, f32);

const SPECS: &[Spec] = &[
    // Canon
    (0x04A9, &["eosr1"], "Canon EOS R1", 24.2),
    (0x04A9, &["eosr3"], "Canon EOS R3", 24.1),
    (0x04A9, &["eosr5"], "Canon EOS R5", 45.0),
    (0x04A9, &["eosr5markii", "eosr5m2", "eosr5ii"], "Canon EOS R5 Mark II", 45.0),
    (0x04A9, &["eosr5c"], "Canon EOS R5 C", 45.0),
    (0x04A9, &["eosr6"], "Canon EOS R6", 20.1),
    (0x04A9, &["eosr6markii", "eosr6m2", "eosr6ii"], "Canon EOS R6 Mark II", 24.2),
    (0x04A9, &["eosr7"], "Canon EOS R7", 32.5),
    (0x04A9, &["eosr8"], "Canon EOS R8", 24.2),
    (0x04A9, &["eosr10"], "Canon EOS R10", 24.2),
    (0x04A9, &["eosr50"], "Canon EOS R50", 24.2),
    (0x04A9, &["eosr100"], "Canon EOS R100", 24.1),
    (0x04A9, &["eosr"], "Canon EOS R", 30.3),
    (0x04A9, &["eosrp"], "Canon EOS RP", 26.2),
    (0x04A9, &["eos5dmarkiv", "eos5dmarkiv"], "Canon EOS 5D Mark IV", 30.4),
    (0x04A9, &["eos5dmarkiii"], "Canon EOS 5D Mark III", 22.3),
    (0x04A9, &["eos5ds"], "Canon EOS 5DS", 50.6),
    (0x04A9, &["eos5dsr"], "Canon EOS 5DS R", 50.6),
    (0x04A9, &["eos6dmarkii"], "Canon EOS 6D Mark II", 26.2),
    (0x04A9, &["eos1dxmarkiii"], "Canon EOS-1D X Mark III", 20.1),
    (0x04A9, &["eos90d"], "Canon EOS 90D", 32.5),
    (0x04A9, &["eos80d"], "Canon EOS 80D", 24.2),
    (0x04A9, &["eos7dmarkii"], "Canon EOS 7D Mark II", 20.2),
    // Nikon
    (0x04B0, &["z9"], "Nikon Z9", 45.7),
    (0x04B0, &["z8"], "Nikon Z8", 45.7),
    (0x04B0, &["z7"], "Nikon Z7", 45.7),
    (0x04B0, &["z7ii", "z72"], "Nikon Z7 II", 45.7),
    (0x04B0, &["z6"], "Nikon Z6", 24.5),
    (0x04B0, &["z6ii", "z62"], "Nikon Z6 II", 24.5),
    (0x04B0, &["z6iii", "z63"], "Nikon Z6III", 24.5),
    (0x04B0, &["z5"], "Nikon Z5", 24.3),
    (0x04B0, &["z50"], "Nikon Z50", 20.9),
    (0x04B0, &["zfc"], "Nikon Z fc", 20.9),
    (0x04B0, &["zf"], "Nikon Zf", 24.5),
    (0x04B0, &["d850"], "Nikon D850", 45.7),
    (0x04B0, &["d810"], "Nikon D810", 36.3),
    (0x04B0, &["d780"], "Nikon D780", 24.5),
    (0x04B0, &["d750"], "Nikon D750", 24.3),
    (0x04B0, &["d500"], "Nikon D500", 20.9),
    (0x04B0, &["d7500"], "Nikon D7500", 20.9),
    (0x04B0, &["d6"], "Nikon D6", 20.8),
    (0x04B0, &["d5"], "Nikon D5", 20.8),
    (0x04B0, &["d3500"], "Nikon D3500", 24.2),
    // Sony
    (0x054C, &["ilce7m4", "a7iv", "alpha7iv"], "Sony A7 IV", 33.0),
    (0x054C, &["ilce7m3", "a7iii", "alpha7iii"], "Sony A7 III", 24.2),
    (0x054C, &["ilce7c", "a7c", "alpha7c"], "Sony A7C", 24.2),
    (0x054C, &["ilce7cm2", "a7cii", "alpha7cii"], "Sony A7C II", 33.0),
    (0x054C, &["ilce7rm3", "a7riii", "alpha7riii"], "Sony A7R III", 42.4),
    (0x054C, &["ilce7rm4", "a7riv", "alpha7riv"], "Sony A7R IV", 61.0),
    (0x054C, &["ilce7rm5", "a7rv", "alpha7rv"], "Sony A7R V", 61.0),
    (0x054C, &["ilce7sm3", "a7siii", "alpha7siii"], "Sony A7S III", 12.1),
    (0x054C, &["ilce9", "a9", "alpha9"], "Sony A9", 24.2),
    (0x054C, &["ilce9m2", "a9ii", "alpha9ii"], "Sony A9 II", 24.2),
    (0x054C, &["ilce9m3", "a9iii", "alpha9iii"], "Sony A9 III", 24.6),
    (0x054C, &["ilce1", "alpha1"], "Sony A1", 50.1),
    (0x054C, &["ilce6400", "a6400", "alpha6400"], "Sony A6400", 24.2),
    (0x054C, &["ilce6600", "a6600", "alpha6600"], "Sony A6600", 24.2),
    (0x054C, &["ilce6700", "a6700", "alpha6700"], "Sony A6700", 26.0),
    (0x054C, &["zve10"], "Sony ZV-E10", 24.2),
    (0x054C, &["zv1"], "Sony ZV-1", 20.1),
    (0x054C, &["ilmefx3", "fx3"], "Sony FX3", 12.1),
    (0x054C, &["ilmefx30", "fx30"], "Sony FX30", 26.0),
    // Fujifilm
    (0x04CB, &["xt5"], "Fujifilm X-T5", 40.2),
    (0x04CB, &["xh2"], "Fujifilm X-H2", 40.2),
    (0x04CB, &["xh2s"], "Fujifilm X-H2S", 26.1),
    (0x04CB, &["xt4"], "Fujifilm X-T4", 26.1),
    (0x04CB, &["xs20"], "Fujifilm X-S20", 26.1),
    (0x04CB, &["xs10"], "Fujifilm X-S10", 26.1),
    (0x04CB, &["xt30ii"], "Fujifilm X-T30 II", 26.1),
    (0x04CB, &["xpro3"], "Fujifilm X-Pro3", 26.1),
    (0x04CB, &["x100v"], "Fujifilm X100V", 26.1),
    (0x04CB, &["x100vi"], "Fujifilm X100VI", 40.2),
    (0x04CB, &["gfx100ii"], "Fujifilm GFX100 II", 102.0),
    (0x04CB, &["gfx100s"], "Fujifilm GFX100S", 102.0),
    (0x04CB, &["gfx50sii"], "Fujifilm GFX50S II", 51.4),
    (0x04CB, &["gfx50r"], "Fujifilm GFX50R", 51.4),
    // Panasonic
    (0x04DA, &["s5", "dcs5"], "Panasonic Lumix S5", 24.2),
    (0x04DA, &["s5ii", "dcs5m2"], "Panasonic Lumix S5 II", 24.2),
    (0x04DA, &["s1", "dcs1"], "Panasonic Lumix S1", 24.2),
    (0x04DA, &["s1r", "dcs1r"], "Panasonic Lumix S1R", 47.3),
    (0x04DA, &["s1h", "dcs1h"], "Panasonic Lumix S1H", 24.2),
    (0x04DA, &["gh6", "dcgh6"], "Panasonic Lumix GH6", 25.2),
    (0x04DA, &["gh5", "dcgh5"], "Panasonic Lumix GH5", 20.3),
    (0x04DA, &["g9", "dcg9"], "Panasonic Lumix G9", 20.3),
    (0x04DA, &["g9ii", "dcg9m2"], "Panasonic Lumix G9 II", 25.2),
    // OM System / Olympus
    (0x07B4, &["om1"], "OM System OM-1", 20.4),
    (0x07B4, &["em1markiii", "em1m3"], "Olympus OM-D E-M1 Mark III", 20.4),
    (0x07B4, &["em1x"], "Olympus OM-D E-M1X", 20.4),
];

const NOISE: &[&str] = &[
    "corporation", "digitalcamera", "omsystem", "olympus", "panasonic", "fujifilm", "lumix",
    "canon", "nikon", "sony", "camera", "digital", "corp", "inc", "ptp", "usb",
];

/// Lowercase letters/digits only, with maker names and filler words removed.
fn normalize(name: &str) -> String {
    let mut s: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_lowercase();
    for w in NOISE {
        s = s.replace(w, "");
    }
    s
}

/// Exact-name match only, so a camera that isn't listed is reported as
/// unknown rather than guessed at.
fn megapixels(d: &Dev) -> Option<(&'static str, f32)> {
    let n = normalize(&d.name);
    SPECS
        .iter()
        .find(|(vid, keys, _, _)| *vid == d.vid && keys.contains(&n.as_str()))
        .map(|(_, _, model, mp)| (*model, *mp))
}

fn mp_text(mp: f32) -> String {
    if (mp * 10.0).round() % 10.0 == 0.0 {
        format!("{} MP", mp as u32)
    } else {
        format!("{mp:.1} MP")
    }
}

// ---------- link speed ----------

/// "5 Gb/s" or "480 Mb/s".
fn speed_text(mbps: u32) -> String {
    if mbps >= 1000 {
        let gb = mbps as f64 / 1000.0;
        if gb.fract() == 0.0 {
            format!("{} Gb/s", gb as u32)
        } else {
            format!("{gb:.1} Gb/s")
        }
    } else {
        format!("{mbps} Mb/s")
    }
}

/// Theoretical ceiling in gigabytes per second (real transfers land lower).
fn max_gbytes(mbps: u32) -> f64 {
    mbps as f64 / 8000.0
}

fn usb_generation(mbps: u32) -> &'static str {
    match mbps {
        0..=2 => "USB 1.0 low speed",
        3..=20 => "USB 1.1 full speed",
        21..=999 => "USB 2.0 High-Speed",
        1000..=7999 => "USB 3.0 SuperSpeed",
        8000..=15999 => "USB 3.1 SuperSpeed+",
        16000..=31999 => "USB 3.2 Gen 2x2 / USB4",
        _ => "USB4 / Thunderbolt",
    }
}

fn verdict(mbps: u32) -> &'static str {
    if mbps >= 5000 {
        "Fast link. Cable and port are running at USB 3 speeds."
    } else if mbps >= 480 {
        "USB 2 speed. Fine for JPEGs, slow for big RAW tethering. If your camera supports \
         USB 3, try a different cable or a blue / USB-C 5-10 Gb/s port. Many cameras are \
         USB 2 only, so this can be normal."
    } else {
        "Very slow link. Something is wrong: try another cable and another port."
    }
}

fn speed_short(d: &Dev) -> String {
    let mut s = String::new();
    if let Some(m) = d.mbps {
        s += &format!("  {}", speed_text(m));
    }
    if is_camera(d) {
        if let Some((_, mp)) = megapixels(d) {
            s += &format!("  {}", mp_text(mp));
        }
    }
    s
}

// ---------- OS queries ----------

fn run(cmd: &str, args: &[&str]) -> Result<String, String> {
    match Command::new(cmd).args(args).output() {
        Ok(out) => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
        Err(e) => Err(format!("could not run `{cmd}`: {e}")),
    }
}

fn list_devices() -> Result<Vec<Dev>, String> {
    if cfg!(target_os = "macos") {
        // Newer macOS (Apple Silicon) keeps the USB list under SPUSBHostDataType and leaves
        // SPUSBDataType empty; older ones are the other way round. Try both.
        let mut last_err = None;
        for ty in ["SPUSBHostDataType", "SPUSBDataType"] {
            match run("system_profiler", &[ty]) {
                Ok(t) => {
                    let devs = parse_mac(&t);
                    if !devs.is_empty() {
                        return Ok(devs);
                    }
                }
                Err(e) => last_err = Some(e),
            }
        }
        match last_err {
            Some(e) => Err(e),
            None => Ok(Vec::new()),
        }
    } else if cfg!(target_os = "windows") {
        let ps = "Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -like 'USB\\VID_*' } \
                  | ForEach-Object { $_.InstanceId + '|' + $_.FriendlyName }";
        run("powershell", &["-NoProfile", "-Command", ps]).map(|t| parse_windows(&t))
    } else {
        list_linux()
    }
}

fn list_linux() -> Result<Vec<Dev>, String> {
    let dir = fs::read_dir("/sys/bus/usb/devices")
        .map_err(|e| format!("could not read /sys/bus/usb/devices: {e}"))?;
    let mut devs = Vec::new();
    for entry in dir.flatten() {
        let p = entry.path();
        let rd = |f: &str| fs::read_to_string(p.join(f)).ok().map(|s| s.trim().to_string());
        let (Some(v), Some(pi)) = (rd("idVendor"), rd("idProduct")) else { continue };
        let (Ok(vid), Ok(pid)) = (u16::from_str_radix(&v, 16), u16::from_str_radix(&pi, 16)) else {
            continue;
        };
        let name = [rd("manufacturer"), rd("product")]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        devs.push(Dev {
            vid,
            pid,
            name: if name.is_empty() { "Unknown".into() } else { name },
            mbps: rd("speed").and_then(|s| parse_mbps(&s)),
        });
    }
    Ok(devs)
}

// ---------- parsers (pure, unit-tested) ----------

fn hex4(s: &str) -> Option<u16> {
    let tok = s.split_whitespace().next()?;
    u16::from_str_radix(tok.trim_start_matches("0x").trim_start_matches("0X"), 16).ok()
}

/// Linux sysfs "speed" file: "1.5", "12", "480", "5000", "10000", "20000".
fn parse_mbps(s: &str) -> Option<u32> {
    s.trim().parse::<f64>().ok().map(|f| f.round() as u32)
}

/// macOS "Up to 5 Gb/s" / "Up to 480 Mb/s".
fn parse_mac_speed(s: &str) -> Option<u32> {
    let toks: Vec<&str> = s.split_whitespace().collect();
    for (i, t) in toks.iter().enumerate() {
        if let Ok(n) = t.parse::<f64>() {
            let unit = toks.get(i + 1)?.to_lowercase();
            return if unit.starts_with("gb") {
                Some((n * 1000.0).round() as u32)
            } else if unit.starts_with("mb") {
                Some(n.round() as u32)
            } else {
                None
            };
        }
    }
    None
}

fn parse_mac(text: &str) -> Vec<Dev> {
    let mut devs = Vec::new();
    let (mut name, mut vid, mut pid, mut mbps) = (String::new(), None, None, None);
    let flush = |devs: &mut Vec<Dev>, name: &str, vid: Option<u16>, pid: Option<u16>, mbps| {
        if let (Some(vid), Some(pid)) = (vid, pid) {
            devs.push(Dev { vid, pid, name: name.to_string(), mbps });
        }
    };
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        // Newer macOS writes "USB Product ID:", "USB Vendor ID:" and "Link Speed:";
        // older versions write "Product ID:", "Vendor ID:" and "Speed:".
        if let Some(v) = t.strip_prefix("USB Product ID:").or_else(|| t.strip_prefix("Product ID:")) {
            pid = hex4(v);
        } else if let Some(v) = t.strip_prefix("USB Vendor ID:").or_else(|| t.strip_prefix("Vendor ID:")) {
            vid = hex4(v);
        } else if let Some(v) = t.strip_prefix("Link Speed:").or_else(|| t.strip_prefix("Speed:")) {
            mbps = parse_mac_speed(v);
        } else if t.ends_with(':') {
            flush(&mut devs, &name, vid, pid, mbps);
            name = t.trim_end_matches(':').to_string();
            vid = None;
            pid = None;
            mbps = None;
        }
    }
    flush(&mut devs, &name, vid, pid, mbps);
    devs
}

fn parse_windows(text: &str) -> Vec<Dev> {
    text.lines()
        .filter_map(|line| {
            let (id, name) = line.trim().split_once('|')?;
            let up = id.to_uppercase();
            let v = up.split("VID_").nth(1)?.get(0..4)?;
            let p = up.split("PID_").nth(1)?.get(0..4)?;
            Some(Dev {
                vid: u16::from_str_radix(v, 16).ok()?,
                pid: u16::from_str_radix(p, 16).ok()?,
                name: if name.trim().is_empty() { "Unknown".into() } else { name.trim().into() },
                mbps: None, // Windows does not expose link speed through this query
            })
        })
        .collect()
}

// ---------- commands ----------

fn print_device(d: &Dev) {
    println!("  - {}", label(d));
    if is_camera(d) {
        match megapixels(d) {
            Some((model, mp)) => {
                println!("    Model: {model}, {} (from built-in list)", mp_text(mp))
            }
            None => println!("    Megapixels: unknown (this model isn't in the built-in list)"),
        }
    }
    match d.mbps {
        Some(m) => {
            println!(
                "    Link speed: {} ({}), up to ~{:.2} GB/s",
                speed_text(m),
                usb_generation(m),
                max_gbytes(m)
            );
            if is_camera(d) {
                println!("    {}", verdict(m));
            }
        }
        None => {
            let why = if cfg!(target_os = "windows") {
                "not available on Windows in this version"
            } else {
                "not reported by the OS"
            };
            println!("    Link speed: {why}");
        }
    }
}

fn report(show_all: bool) -> ExitCode {
    let devices = match list_devices() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Couldn't scan USB: {e}");
            return ExitCode::from(2);
        }
    };
    let shown: Vec<&Dev> = devices.iter().filter(|d| show_all || is_camera(d)).collect();
    if !shown.is_empty() {
        println!("{}", if show_all { "USB devices:" } else { "Camera detected over USB:" });
        for d in &shown {
            print_device(d);
        }
        if !show_all {
            println!("\nCamera and cable are talking. If Capture One still can't see it,");
            println!("check the camera's USB mode (PC/Tether) and quit apps that grab cameras.");
            println!("Note: link speed is what the cable, port and camera agreed on, not a");
            println!("measured transfer. USB doesn't report megapixels; those come from a");
            println!("built-in list of common models and may be missing for newer cameras.");
        }
        return ExitCode::SUCCESS;
    }
    println!("No camera found.");
    if devices.is_empty() {
        println!("(No USB devices listed at all. Check permissions or the scan tool.)");
    } else {
        println!("({} other USB devices seen, so USB scanning itself works.)", devices.len());
    }
    println!("\nTry, in order:");
    println!("  1. Camera ON, USB mode set to PC/Tether (not Mass Storage)");
    println!("  2. A different cable: many are charge-only and carry no data");
    println!("  3. A port directly on the computer, not a hub");
    println!("  4. Quit Photos / Image Capture / Lightroom, then run again");
    println!("  5. Run with --all to see whether the camera shows up under another name");
    ExitCode::from(1)
}

fn watch(show_all: bool) -> ExitCode {
    println!("Watching USB. Plug in, unplug, or wiggle the cable. Ctrl+C to stop.\n");
    let start = Instant::now();
    let mut previous: Option<BTreeSet<Dev>> = None;
    loop {
        match list_devices() {
            Ok(devs) => {
                let current: BTreeSet<Dev> =
                    devs.into_iter().filter(|d| show_all || is_camera(d)).collect();
                let t = start.elapsed().as_secs();
                match &previous {
                    None => {
                        if current.is_empty() {
                            println!("Now: no camera");
                        }
                        for d in &current {
                            println!("Now: {}{}", label(d), speed_short(d));
                        }
                    }
                    Some(prev) => {
                        for d in current.difference(prev) {
                            println!("+{t:>4}s  CONNECTED     {}{}", label(d), speed_short(d));
                        }
                        for d in prev.difference(&current) {
                            println!("+{t:>4}s  DISCONNECTED  {}", label(d));
                        }
                    }
                }
                previous = Some(current);
            }
            Err(e) => {
                eprintln!("Couldn't scan USB: {e}");
                return ExitCode::from(2);
            }
        }
        thread::sleep(Duration::from_millis(1500));
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("camera-check [--watch] [--all]");
        return ExitCode::SUCCESS;
    }
    let show_all = args.iter().any(|a| a == "--all");
    if args.iter().any(|a| a == "--watch") {
        watch(show_all)
    } else {
        report(show_all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac() {
        let sample = "USB:\n\n    USB 3.1 Bus:\n\n      Host Controller Driver: AppleT8112USBXHCI\n\n        EOS R6:\n\n          Product ID: 0x32b4\n          Vendor ID: 0x04a9  (Canon Inc.)\n          Version: 1.00\n          Speed: Up to 5 Gb/s\n\n        USB Hub:\n\n          Product ID: 0x0610\n          Vendor ID: 0x05e3  (Genesys Logic, Inc.)\n          Speed: Up to 480 Mb/s\n";
        let d = parse_mac(sample);
        assert_eq!(d.len(), 2);
        assert_eq!(d[0], Dev { vid: 0x04a9, pid: 0x32b4, name: "EOS R6".into(), mbps: Some(5000) });
        assert_eq!(d[1].mbps, Some(480));
        assert!(is_camera(&d[0]));
        assert!(!is_camera(&d[1]));
    }

    #[test]
    fn windows() {
        let d = parse_windows("USB\\VID_04B0&PID_0450\\000012345|Nikon Z6\nUSB\\VID_8087&PID_0033\\5&2|\n");
        assert_eq!(d.len(), 2);
        assert_eq!(d[0], Dev { vid: 0x04b0, pid: 0x0450, name: "Nikon Z6".into(), mbps: None });
        assert_eq!(d[1].name, "Unknown");
        assert!(is_camera(&d[0]) && !is_camera(&d[1]));
    }

    #[test]
    fn speeds() {
        assert_eq!(parse_mbps("480\n"), Some(480));
        assert_eq!(parse_mbps("1.5"), Some(2));
        assert_eq!(parse_mbps("10000"), Some(10000));
        assert_eq!(parse_mac_speed(" Up to 10 Gb/s"), Some(10000));
        assert_eq!(parse_mac_speed(" Up to 480 Mb/s"), Some(480));
        assert_eq!(parse_mac_speed(" Up to 12 Mb/s"), Some(12));
        assert_eq!(speed_text(5000), "5 Gb/s");
        assert_eq!(speed_text(480), "480 Mb/s");
        assert_eq!(usb_generation(480), "USB 2.0 High-Speed");
        assert_eq!(usb_generation(5000), "USB 3.0 SuperSpeed");
        assert_eq!(usb_generation(10000), "USB 3.1 SuperSpeed+");
        assert!((max_gbytes(5000) - 0.625).abs() < 1e-9);
        assert!(verdict(480).starts_with("USB 2"));
        assert!(verdict(5000).starts_with("Fast"));
    }

    #[test]
    fn mac_host_format_real_output() {
        // Real `system_profiler SPUSBHostDataType` output from an Apple Silicon Mac (trimmed).
        let sample = r#"USB:

    USB 3.1 Bus:

      Location ID: 0x00000000
      Connection Type: Built-in
      Driver: AppleT8112USBXHCI

    USB 3.1 Bus:

      Location ID: 0x02000000
      Connection Type: Built-in
      Driver: AppleT8112USBXHCI

        USB3.1 Hub:

          Location ID: 0x02200000
          Connection Type: Removable
          Manufacturer: VIA Labs, Inc.
          Serial Number: 000000001
          Link Speed: 10 Gb/s
          USB Vendor ID: 0x2109
          USB Product ID: 0x0822
          USB Product Version: 0x9013

            USB3.1 Hub:

              Location ID: 0x02210000
              Connection Type: Removable
              Manufacturer: VIA Labs, Inc.
              Serial Number: 000000001
              Link Speed: 10 Gb/s
              USB Vendor ID: 0x2109
              USB Product ID: 0x0822
              USB Product Version: 0x9013

                ILCE-7RM5:

                  Location ID: 0x02211000
                  Connection Type: Removable
                  Manufacturer: Sony
                  Serial Number: D085E014DB66
                  Link Speed: 10 Gb/s
                  USB Vendor ID: 0x054c
                  USB Product ID: 0x0e0c
                  USB Product Version: 0x0100
                  Power Allocated: 4.48 W (896 mA)

        USB2.0 Hub:

          Location ID: 0x02100000
          Connection Type: Removable
          Manufacturer: VIA Labs, Inc.
          Serial Number: 000000001
          Link Speed: 480 Mb/s
          USB Vendor ID: 0x2109
          USB Product ID: 0x2822
          USB Product Version: 0x9013
"#;
        let d = parse_mac(sample);
        assert_eq!(d.len(), 4, "three hubs and one camera, buses have no IDs");
        let cam = d.iter().find(|x| x.name == "ILCE-7RM5").expect("camera parsed");
        assert_eq!((cam.vid, cam.pid, cam.mbps), (0x054c, 0x0e0c, Some(10000)));
        assert_eq!(d.iter().filter(|x| is_camera(x)).count(), 1, "hubs are not cameras");
        assert_eq!(megapixels(cam), Some(("Sony A7R V", 61.0)));
        assert_eq!(usb_generation(10000), "USB 3.1 SuperSpeed+");
    }

    fn cam(vid: u16, name: &str) -> Dev {
        Dev { vid, pid: 0, name: name.into(), mbps: None }
    }

    #[test]
    fn megapixel_lookup() {
        assert_eq!(megapixels(&cam(0x04A9, "EOS R6")), Some(("Canon EOS R6", 20.1)));
        assert_eq!(megapixels(&cam(0x04A9, "Canon EOS R6 Mark II")), Some(("Canon EOS R6 Mark II", 24.2)));
        assert_eq!(megapixels(&cam(0x04B0, "Z 6_2")), Some(("Nikon Z6 II", 24.5)));
        assert_eq!(megapixels(&cam(0x054C, "ILCE-7M4")), Some(("Sony A7 IV", 33.0)));
        assert_eq!(megapixels(&cam(0x04CB, "X-T5")), Some(("Fujifilm X-T5", 40.2)));
        // not in the list: must be unknown, never a guess from a similar name
        assert_eq!(megapixels(&cam(0x04A9, "EOS R9")), None);
        // right name, wrong maker
        assert_eq!(megapixels(&cam(0x054C, "EOS R6")), None);
        assert_eq!(mp_text(45.0), "45 MP");
        assert_eq!(mp_text(24.2), "24.2 MP");
    }
}
