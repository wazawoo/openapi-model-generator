use clap::{ArgAction, Parser};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
pub struct Args {
    /// path to openapi spec (json)
    #[arg(short, long)]
    pub input: PathBuf,

    /// output folder path for generated files
    #[arg(short, long, default_value = "./generated")]
    pub output: PathBuf,

    /// generate request models
    #[arg(long, action = ArgAction::Set, default_value_t = true)]
    pub generate_request_models: bool,

    /// generate response models
    #[arg(long, action = ArgAction::Set, default_value_t = true)]
    pub generate_response_models: bool,

    /// path to one-column csv file containing COL1: model names to skip during generation
    #[arg(long)]
    pub skip_models_csv: Option<PathBuf>,

    /// path to two-column csv file containing COL1: model names to replace, and COL2: their replacements
    #[arg(long)]
    pub replace_models_csv: Option<PathBuf>,

    /// path to one-column csv file containing COL1: lines to add to start of tests module (`mod tests { ---HERE--- }`)
    #[arg(long)]
    pub tests_header: Option<PathBuf>,

    /// path to two-column csv file containing COL1: parameter key, and COL2: parameter value
    #[arg(long)]
    pub test_parameters: Option<PathBuf>,

    /// type name to use for requests client
    #[arg(long, default_value = "ApiClient")]
    pub client_name: String,

    /// type name to use for request protocol
    #[arg(long, default_value = "ApiRequest")]
    pub request_protocol: String,

    /// path to one-column csv file containing COL1: lines to add to start of routes.rs
    #[arg(long)]
    pub routes_header: Option<PathBuf>,
}
