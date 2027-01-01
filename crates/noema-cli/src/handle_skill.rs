use anyhow::Result;

use crate::commands::*;

/// Handle skill.
pub fn handle_skill(sub: &SkillCommands) -> Result<()> {
    match sub {
        SkillCommands::List => {
            noema_cli::skill::run_list()?;
        },
        SkillCommands::Show { name } => {
            noema_cli::skill::run_show(name)?;
        },
        SkillCommands::Install { path } => {
            noema_cli::skill::run_install(path)?;
        },
        SkillCommands::Remove { name } => {
            noema_cli::skill::run_remove(name)?;
        },
    }
    Ok(())
}
