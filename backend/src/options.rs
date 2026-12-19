//! Settings shared by the command line tool and the desktop app,
//! read from words like `--ps5 192.168.0.50` or `--replay file.bin`.

use std::net::IpAddr;
use std::path::PathBuf;

use crate::gt7::PacketType;

#[derive(Clone, Debug)]
pub struct Options {
    pub ps5: Option<IpAddr>,
    pub packet_type: PacketType,
    pub replay: Option<PathBuf>,
    pub speed: f64,
    pub port: u16,
    pub record: bool,
    pub open_browser: bool,
    pub summary: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            ps5: None,
            packet_type: PacketType::Tilde, // has the most data
            replay: None,
            speed: 1.0,
            port: 8000,
            record: true,
            open_browser: true,
            summary: false,
        }
    }
}

pub const HELP: &str = "\
Options:
  --ps5 IP         PS5 address (found by itself if left out)
  --type A|B|~     packet type to ask for: \"~\" has the most data, \"A\" is the oldest
  --replay FILE    play a recording instead of the PS5
  --speed X        replay speed, 2 = twice as fast
  --port N         web page port (default 8000)
  --no-record      do not save a recording
  --no-browser     do not open the browser
  --summary        (replay only) print stats instead of playing";

impl Options {
    /// Reads options from a list of words. A word without `--` is taken as
    /// the file to replay. Unknown words give an error message.
    pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Result<Options, String> {
        let mut o = Options::default();
        let mut it = args.into_iter();
        while let Some(arg) = it.next() {
            let mut value = |name: &str| it.next().ok_or(format!("{name} needs a value"));
            match arg.as_str() {
                "--ps5" => {
                    o.ps5 = Some(
                        value("--ps5")?
                            .parse()
                            .map_err(|_| "--ps5 needs an IP address like 192.168.0.50")?,
                    )
                }
                "--type" => {
                    o.packet_type = PacketType::from_letter(&value("--type")?)
                        .ok_or("--type must be A, B or ~")?
                }
                "--replay" => o.replay = Some(value("--replay")?.into()),
                "--speed" => {
                    o.speed = value("--speed")?
                        .parse()
                        .map_err(|_| "--speed needs a number")?
                }
                "--port" => {
                    o.port = value("--port")?
                        .parse()
                        .map_err(|_| "--port needs a number")?
                }
                "--no-record" => o.record = false,
                "--no-browser" => o.open_browser = false,
                "--summary" => o.summary = true,
                s if !s.starts_with('-') => o.replay = Some(s.into()),
                s => return Err(format!("Unknown option: {s}")),
            }
        }
        if o.speed <= 0.0 {
            return Err("--speed must be more than 0".into());
        }
        Ok(o)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn reads_options() {
        let o = Options::parse(words(
            "--ps5 192.168.0.104 --type A --no-record --port 8001",
        ))
        .unwrap();
        assert_eq!(o.ps5.unwrap().to_string(), "192.168.0.104");
        assert_eq!(o.packet_type, PacketType::A);
        assert!(!o.record);
        assert_eq!(o.port, 8001);
        let o = Options::parse(words("laps.bin --summary")).unwrap();
        assert_eq!(o.replay.unwrap().to_str(), Some("laps.bin"));
        assert!(o.summary);
        assert!(Options::parse(words("--bogus")).is_err());
        assert!(Options::parse(words("--type X")).is_err());
    }
}
