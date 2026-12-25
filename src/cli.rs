// SPDX-License-Identifier: AGPL-3.0-or-later

use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(version = env!("COBIA_VERSION"), about)]
pub struct Cli {
    #[arg(long, short, env = "COBIA_CONFIG", global = true, value_name = "FILE")]
    pub config: Option<PathBuf>,

    #[arg(long, env = "COBIA_DATA_DIR", global = true, value_name = "DIR")]
    pub data_dir: Option<PathBuf>,

    /// The key that seals secret settings; `secret.key` in the data directory by default.
    #[arg(long, env = "COBIA_SECRET_KEY_FILE", global = true, value_name = "FILE")]
    pub secret_key_file: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    Serve,
    Paths,
    Check,
    ResetPassword {
        username: String,
        #[arg(long)]
        password: Option<String>,
    },
    /// Seal every secret setting again with a new key encryption key.
    RotateSecretKey,
    #[command(hide = true)]
    ProbeHw {
        transcode: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hidden_probe_hw_subcommand() {
        let cli = Cli::try_parse_from(["cobia", "probe-hw", "{\"hardware\":\"software\"}"]).unwrap();
        assert!(
            matches!(cli.command, Some(Command::ProbeHw { transcode }) if transcode == "{\"hardware\":\"software\"}")
        );
    }
}
