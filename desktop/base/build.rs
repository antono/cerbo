fn main() {
    glib_build_tools::compile_resources(&["data"], "data/cerbo.gresource.xml", "cerbo.gresource");
}
