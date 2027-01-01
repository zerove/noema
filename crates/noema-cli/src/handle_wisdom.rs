use anyhow::Result;

use crate::commands::WisdomCommands;

pub(crate) async fn handle_wisdom(sub: &WisdomCommands) -> Result<()> {
    match sub {
        WisdomCommands::Record { category, content } => {
            noema_cli::tools::wisdom_record(category, content).await?;
            println!("Recorded wisdom in category: {category}");
        },
        WisdomCommands::List => {
            let categories = noema_cli::tools::wisdom_list().await?;
            if categories.is_empty() {
                println!("No wisdom categories found.");
            } else {
                println!("Available wisdom categories:");
                for cat in &categories {
                    println!("  {cat}");
                }
            }
        },
        WisdomCommands::Show { category } => {
            let content = noema_cli::tools::wisdom_get(category).await?;
            println!("--- Wisdom: {} ---\n{content}", category);
        },
        WisdomCommands::Delete { category } => {
            noema_cli::tools::wisdom_delete(category).await?;
            println!("Deleted wisdom category: {category}");
        },
        WisdomCommands::Inject => {
            let context = noema_cli::tools::wisdom_inject().await?;
            if context.is_empty() {
                println!("No wisdom to inject.");
            } else {
                println!("{context}");
            }
        },
    }
    Ok(())
}
