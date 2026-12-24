//! 通过 rh-cli 调用 RunningHub ComfyUI 工作流替换视频人物。
use rh_cli::api::Client;
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    path::Path,
};
use tempfile::NamedTempFile;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("文件读写失败：{0}")]
    Io(#[from] io::Error),
    #[error(transparent)]
    RunningHub(#[from] rh_cli::Error),
    #[error("{0}")]
    Invalid(&'static str),
}

/// 节点编号取自工作流导出的 API JSON，输入字段分别为 video 和 image。
pub struct Workflow<'a> {
    pub id: &'a str,
    pub video_node: &'a str,
    pub image_node: &'a str,
}

impl Workflow<'_> {
    fn nodes(&self, video: &str, image: &str) -> Value {
        json!([
            {"nodeId":self.video_node,"fieldName":"video","fieldValue":video},
            {"nodeId":self.image_node,"fieldName":"image","fieldValue":image}
        ])
    }
}

pub struct RunningHub {
    client: Client,
}

fn result_url<'a>(body: &'a Value, node: Option<&str>) -> Result<&'a str, Error> {
    let mut videos = body["data"]
        .as_array()
        .ok_or(Error::Invalid("任务缺少输出列表"))?
        .iter()
        .filter(|item| {
            node.is_none_or(|id| item["nodeId"] == id)
                && item["fileType"].as_str().is_some_and(|t| {
                    t.eq_ignore_ascii_case("mp4") || t == "video/mp4" || t == "video"
                })
        });
    let raw = videos
        .next()
        .and_then(|v| v["fileUrl"].as_str())
        .ok_or(Error::Invalid("未找到目标 MP4 视频，请核对输出节点"))?;
    if videos.next().is_some() {
        return Err(Error::Invalid(
            "存在多个视频，请设置 RUNNINGHUB_OUTPUT_NODE 后用 fetch 获取结果",
        ));
    }
    Ok(raw)
}

impl RunningHub {
    pub fn new(key: String) -> Result<Self, Error> {
        if key.trim().is_empty() {
            return Err(Error::Invalid("API Key 不能为空"));
        }
        Ok(Self {
            client: Client::new(&key, false)?,
        })
    }

    /// 上传两个输入并提交一次计费任务。保留返回的 ID 以便恢复下载。
    pub fn submit(
        &self,
        workflow: &Workflow<'_>,
        video: &Path,
        image: &Path,
    ) -> Result<String, Error> {
        if [workflow.id, workflow.video_node, workflow.image_node]
            .iter()
            .any(|s| s.trim().is_empty())
        {
            return Err(Error::Invalid("工作流和输入节点 ID 不能为空"));
        }
        for path in [video, image] {
            let meta = path.metadata()?;
            if !meta.is_file() || meta.len() == 0 {
                return Err(Error::Invalid("输入必须为非空文件"));
            }
        }
        let video = self.client.workflow_input(video)?;
        let image = self.client.workflow_input(image)?;
        Ok(self
            .client
            .submit_workflow(workflow.id, workflow.nodes(&video, &image))?)
    }

    /// 只轮询已有任务，不重复提交。超时不会取消云端任务。
    pub fn fetch(&self, id: &str, node: Option<&str>, output: &Path) -> Result<(), Error> {
        let body = self.client.workflow_outputs(id)?;
        let video = self
            .client
            .download_workflow_output(result_url(&body, node)?)?;
        save(video, output)
    }
}

fn save(mut video: impl Read, output: &Path) -> Result<(), Error> {
    let mut header = [0; 12];
    video.read_exact(&mut header)?;
    if &header[4..8] != b"ftyp" {
        return Err(Error::Invalid("结果不是 MP4 视频"));
    }
    let mut file = NamedTempFile::new_in(output.parent().unwrap_or(Path::new(".")))?;
    file.write_all(&header)?;
    if io::copy(&mut video, &mut file)? == 0 {
        return Err(Error::Invalid("视频内容为空"));
    }
    file.persist_noclobber(output).map_err(|err| err.error)?;
    Ok(())
}

#[cfg(test)]
mod tests;
