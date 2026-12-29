//! Regenerate with cargo run --quiet -p axxt --example reference > docs/COMMANDS.md
use axxt_core::{Access, tools};
fn main() {
    let mut list: Vec<_> = tools().iter().collect();
    list.sort_by_key(|t| t.name);
    println!("# 命令与 MCP 工具\n");
    println!(
        "macOS 和 Linux 的 CLI 与 MCP 共用 {} 个操作。参数后的 ∗ 表示必填。用 `axxt schema` 查看完整输入定义。\n",
        list.len()
    );
    println!(
        "仅限终端的入口有 `login`、`mcp`、`demo mcp`、`ui`、`serve`、`access-key`、`health`、`import-session`、`credentials`、`schema`、`stage` 和 `reviewed`。单项操作可传 `--account-id`，在 MCP 中传 `account_id`。批量操作在每项内指定。配对和撤销在图形界面完成。\n"
    );
    println!("| CLI | MCP | 范围 | 参数 | 用途 |\n| --- | --- | --- | --- | --- |");
    for tool in list {
        let access = match tool.access {
            Access::File => "本机文件",
            Access::Commit => "执行操作",
            Access::Read => "查询",
            Access::Preview => "预览或打开页面",
            Access::Local => "本机状态",
            Access::Session => "会话",
        };
        let args = tool.schema["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(|k| {
                let required = tool.schema["required"]
                    .as_array()
                    .is_some_and(|list| list.iter().any(|v| v == k));
                format!(
                    "`--{}`{}",
                    k.replace('_', "-"),
                    if required { "∗" } else { "" }
                )
            })
            .collect::<Vec<_>>();
        let args = if args.is_empty() {
            "—".to_owned()
        } else {
            args.join(" ")
        };
        println!(
            "| `axxt {}` | `ax_{}` | {access} | {args} | {} |",
            tool.name.replace('_', "-"),
            tool.name,
            tool.description.replace('|', "\\|")
        );
    }
    println!("\n由 [Rust 工具目录](../crates/core/src/catalog.rs) 自动生成。");
}
