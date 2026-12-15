//! Embeds the icon, the manifest and the file's details into the Windows executable.

#[path = "../../assets/resources.rs"]
mod resources;

fn main() {
    resources::embed("COMMAND_LINE");
}
