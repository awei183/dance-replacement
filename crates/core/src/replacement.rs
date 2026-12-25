use super::{Error, RunningHub};
use rh_cli::{
    app_run::{apply_registered_parameters, expand_home, shortcut_overrides},
    registry::{Execution, Registry, configured_database_path},
};
use serde_json::json;
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

impl RunningHub {
    pub fn submit_app(&self, id: &str, video: &str, image: &str) -> Result<String, Error> {
        let mut registry = Registry::open(configured_database_path(None)?)?;
        self.submit_registered(&mut registry, id, video, image)
    }

    pub(super) fn submit_registered(
        &self,
        registry: &mut Registry,
        id: &str,
        video: &str,
        image: &str,
    ) -> Result<String, Error> {
        self.client.guard_registry(registry);
        let app = if id.bytes().all(|b| b.is_ascii_digit()) {
            registry.app_by_remote_id(id)?
        } else {
            registry.app(id)?
        }
        .ok_or(Error::Invalid(
            "应用 ID 未注册，请先使用 rh registry import 导入，或用 rh registry list 查看",
        ))?;
        registry.ensure_execution_capacity(&app.id, None)?;
        let remote = app
            .remote_id
            .parse::<u64>()
            .ok()
            .filter(|n| *n != 0)
            .ok_or(Error::Invalid("注册库中的 RunningHub 应用 ID 无效"))?;
        let overrides = shortcut_overrides(&app, Some(video), &[image.to_owned()])?;
        let resolved = app.resolve_parameters(&overrides)?;
        for input in [video, image] {
            let meta = expand_home(input).metadata()?;
            if !meta.is_file() || meta.len() == 0 {
                return Err(Error::Invalid("输入必须为非空文件"));
            }
        }
        let mut nodes = Vec::new();
        apply_registered_parameters(&mut nodes, &resolved, |path| self.client.upload(path))?;
        let mut record = Execution::new(app.id, json!({"webappId":app.remote_id,"nodes":nodes}));
        record.started_at = Some(now_ms());
        registry.reserve_execution(&record, None)?;
        let task = match self.client.submit_app(remote, nodes) {
            Ok(task) => task,
            Err(err) => {
                if err.code != "API_ERROR" {
                    record.mark_failed(err.message.clone(), now_ms());
                    registry.upsert_execution(&record)?;
                }
                return Err(err.into());
            }
        };
        record.mark_submitted(&task);
        registry.upsert_execution(&record).map_err(|err| {
            rh_cli::Error::new(
                err.code,
                format!("任务 {task} 已提交，记录失败：{err}。请勿重复提交"),
            )
        })?;
        Ok(task)
    }

    pub fn fetch(&self, id: &str, node: Option<&str>, output: &Path) -> Result<(), Error> {
        let path = configured_database_path(None)?;
        if !path.try_exists()? {
            return self.download_video(&self.client.workflow_outputs(id)?, node, output);
        }
        let mut registry = Registry::open(path)?;
        self.client.guard_registry(&mut registry);
        let Some(mut record) = registry.execution_by_task_id(id)? else {
            return self.download_video(&self.client.workflow_outputs(id)?, node, output);
        };
        let result = self
            .client
            .poll(id)
            .map_err(Error::from)
            .and_then(|body| self.download_video(&body, node, output));
        match &result {
            Ok(()) => record.mark_succeeded(vec![output.display().to_string()], now_ms()),
            Err(Error::RunningHub(err)) if matches!(err.code, "API_ERROR" | "TASK_TIMEOUT") => {
                return result;
            }
            Err(_) if record.is_terminal() => return result,
            Err(err) => record.mark_failed(err.to_string(), now_ms()),
        }
        registry.upsert_execution(&record)?;
        result
    }
}
