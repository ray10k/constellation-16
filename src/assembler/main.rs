use clap::Parser;

//Starting point for the Observatory assembler.
#[derive(Parser,Debug)]
struct Args {
    #[arg(
        help="Source files to assemble. More than one will fail (for now)"
    )]
    source_files: Vec<String>
}

fn main() {

}
