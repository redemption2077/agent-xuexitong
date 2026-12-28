use axxt_core::{Access, Core, INSTRUCTIONS, VERSION, tools};
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt, model::*, service::RequestContext};
use serde_json::Value;
use std::sync::Arc;
use tokio::sync::Semaphore;

#[derive(Clone)]
pub struct Service {
    pub core: Core,
    gate: Arc<Semaphore>,
    read_only: bool,
}

impl Service {
    pub fn new(core: Core, read_only: bool) -> Self {
        Self {
            core,
            gate: Arc::new(Semaphore::new(1)),
            read_only,
        }
    }
    fn list(&self) -> impl Iterator<Item = Tool> + '_ {
        tools()
            .iter()
            .filter(|t| !self.read_only || t.access == Access::Read)
            .map(|s| {
                let read = s.access == Access::Read;
                let schema = s
                    .schema
                    .as_object()
                    .expect("generated input object")
                    .clone();
                Tool::new(format!("ax_{}", s.name), s.description, schema).with_annotations(
                    ToolAnnotations::new()
                        .read_only(read)
                        .idempotent(read)
                        .destructive(matches!(s.access, Access::Commit | Access::Session))
                        .open_world(s.online),
                )
            })
    }
    pub async fn invoke(&self, name: String, args: Value) -> Value {
        let Ok(permit) = self.gate.clone().acquire_owned().await else {
            return failure();
        };
        let engine = self.core.clone();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            engine.call(&name, args)
        })
        .await
        .unwrap_or_else(|_| failure())
    }
}
fn failure() -> Value {
    axxt_core::Problem::new("INTERNAL", "调用中断。若涉及写入，请先核对平台记录。").response()
}
impl ServerHandler for Service {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("agent-xuexitong", VERSION))
            .with_instructions(INSTRUCTIONS.trim())
    }
    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        if request.is_some_and(|p| p.cursor.is_some()) {
            return Err(ErrorData::invalid_params("不支持此分页标记", None));
        }
        Ok(ListToolsResult::with_all_items(self.list().collect()))
    }
    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.list().find(|v| v.name == name)
    }
    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let Some(name) = request
            .name
            .strip_prefix("ax_")
            .filter(|_| self.get_tool(&request.name).is_some())
        else {
            return Err(ErrorData::invalid_params("未知或未启用的学习通工具", None));
        };
        let r = self
            .invoke(
                name.to_owned(),
                Value::Object(request.arguments.unwrap_or_default()),
            )
            .await;
        let result = if r["ok"] == true {
            CallToolResult::structured(r)
        } else {
            CallToolResult::structured_error(r)
        };
        Ok(result.into())
    }
}
pub async fn stdio(server: Service) -> Result<(), &'static str> {
    let running = server
        .serve(rmcp::transport::stdio())
        .await
        .map_err(|_| "MCP 初始化失败")?;
    running.waiting().await.map_err(|_| "MCP 连接中断")?;
    Ok(())
}
