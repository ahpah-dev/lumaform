fn main() {
    std::process::exit(lumaform::agent::serve::run(std::env::args().skip(1).collect()));
}
