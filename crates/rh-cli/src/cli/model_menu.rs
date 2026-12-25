use std::io::{self, IsTerminal, Write};

use clap::Args;
use serde_json::Value;

use super::{Context, Error, Input, Model, Options, Result};

#[derive(Debug, Args)]
pub(crate) struct Image {
    /// 图片提示词。
    #[arg(short, long)]
    prompt: String,
    /// 模型编号、名称或别名。
    #[arg(short, long)]
    model: Option<String>,
    #[command(flatten)]
    options: Options,
}

#[derive(Debug, Args)]
pub(crate) struct Video {
    /// 视频提示词。
    #[arg(short, long)]
    prompt: String,
    /// 模型编号、名称或别名。
    #[arg(short, long)]
    model: Option<String>,
    /// 视频时长，未指定时使用模型默认值。
    #[arg(long, allow_negative_numbers = true)]
    duration: Option<i64>,
    #[command(flatten)]
    options: Options,
}

impl Image {
    pub(crate) fn run(self, ctx: &Context) -> Result<Value> {
        shortcut(ctx, "图片", &IMAGES, self.model, self.prompt, self.options)
    }
}

impl Video {
    pub(crate) fn run(self, ctx: &Context) -> Result<Value> {
        let (model, prompt, options) = self.into_parts();
        shortcut(ctx, "视频", &VIDEOS, model, prompt, options)
    }

    pub(super) fn into_parts(mut self) -> (Option<String>, String, Options) {
        if let Some(seconds) = self.duration {
            self.options.param.push(format!("duration={seconds}"));
        }
        (self.model, self.prompt, self.options)
    }
}

pub(super) struct Choice {
    name: &'static str,
    description: &'static str,
    pub(super) text: &'static str,
    pub(super) image: &'static str,
    aliases: &'static [&'static str],
}

pub(super) const IMAGES: [Choice; 5] = [
    Choice {
        name: "全能图片PRO",
        description: "香蕉Pro同款，默认推荐，综合效果最好",
        text: "rhart-image-n-pro/text-to-image",
        image: "rhart-image-n-pro/edit",
        aliases: &["全能", "pro", "效果最好", "默认"],
    },
    Choice {
        name: "全能图片V2",
        description: "香蕉2同款，最快最便宜",
        text: "rhart-image-n-g31-flash/text-to-image",
        image: "rhart-image-n-g31-flash/image-to-image",
        aliases: &["v2", "最快", "便宜"],
    },
    Choice {
        name: "悠船 v7",
        description: "Midjourney 风格，欧美大片质感",
        text: "youchuan/text-to-image-v7",
        image: "rhart-image-n-pro/edit",
        aliases: &["悠船", "midjourney", "mj"],
    },
    Choice {
        name: "GPT Image 2",
        description: "GPT image2 同款，语义理解强，改图也很稳",
        text: "rhart-image-g-2/text-to-image",
        image: "rhart-image-g-2/image-to-image",
        aliases: &["gpt", "g-2", "image 2"],
    },
    Choice {
        name: "Seedream v5",
        description: "字节跳动出品，写实照片感超强",
        text: "seedream-v5-lite/text-to-image",
        image: "seedream-v5-lite/image-to-image",
        aliases: &["seedream", "种子", "写实", "照片"],
    },
];

pub(super) const VIDEOS: [Choice; 8] = [
    Choice {
        name: "全能视频V3.1 Fast",
        description: "我最推荐的！又快效果又好，性价比之王",
        text: "rhart-video-v3.1-fast/text-to-video",
        image: "rhart-video-v3.1-fast/image-to-video",
        aliases: &["全能", "fast", "最快", "便宜", "默认"],
    },
    Choice {
        name: "全能视频X",
        description: "Grok 驱动，画面想象力超强，创意天花板",
        text: "rhart-video-g/text-to-video",
        image: "rhart-video-g/image-to-video",
        aliases: &["x", "grok", "创意"],
    },
    Choice {
        name: "可灵 v3.0 Pro",
        description: "运动特别自然，拍人物选它准没错",
        text: "kling-v3.0-pro/text-to-video",
        image: "kling-v3.0-pro/image-to-video",
        aliases: &["可灵", "kling", "人物"],
    },
    Choice {
        name: "全能视频V3.1 Pro",
        description: "电影感拉满，适合风景大片",
        text: "rhart-video-v3.1-pro/text-to-video",
        image: "rhart-video-v3.1-pro/image-to-video",
        aliases: &["pro", "电影", "风景"],
    },
    Choice {
        name: "Vidu Q3 Pro",
        description: "风格化独特，适合创意类短片",
        text: "vidu/text-to-video-q3-pro",
        image: "vidu/image-to-video-q3-pro",
        aliases: &["vidu", "q3"],
    },
    Choice {
        name: "全能视频S",
        description: "Sora 同款引擎效果好，但最近模型负载比较高，可能要多等一会儿",
        text: "rhart-video-s/text-to-video",
        image: "rhart-video-s/image-to-video",
        aliases: &["sora", "视频s"],
    },
    Choice {
        name: "海螺 Hailuo",
        description: "速度快画面细腻，适合创意类内容",
        text: "minimax/hailuo-02/t2v-pro",
        image: "minimax/hailuo-2.3-fast/image-to-video",
        aliases: &["海螺", "hailuo", "minimax"],
    },
    Choice {
        name: "Seedance 2.0",
        description: "效果超赞！最长15秒+自动配音+支持真人，最高4K，价格偏高",
        text: "rhart-video/sparkvideo-2.0/text-to-video",
        image: "rhart-video/sparkvideo-2.0/image-to-video",
        aliases: &["seedance", "种子", "15秒", "长视频", "4k", "自动配音"],
    },
];

pub(super) fn choice_index(choices: &[Choice], raw: &str) -> usize {
    let raw = raw.trim();
    if raw.bytes().all(|c| c.is_ascii_digit())
        && let Ok(n) = raw.parse::<usize>()
        && (1..=choices.len()).contains(&n)
    {
        return n - 1;
    }
    let query = raw.to_lowercase();
    choices
        .iter()
        .position(|c| {
            c.name.to_lowercase().contains(&query)
                || c.aliases.iter().any(|alias| alias.contains(&query))
        })
        .unwrap_or(0)
}

fn prompt_choice(label: &str, choices: &[Choice]) -> Result<String> {
    let mut answer = String::new();
    eprintln!("{label}模型");
    for (index, c) in choices.iter().enumerate() {
        eprintln!("{}\t{}\t{}", index + 1, c.name, c.description);
    }
    eprint!("说个数字就行，不填默认 1：");
    io::stderr()
        .flush()
        .and_then(|_| io::stdin().read_line(&mut answer))
        .map_err(|e| Error::new("INVALID_COMMAND", format!("无法读取模型选择：{e}")))?;
    Ok(answer)
}

fn shortcut(
    ctx: &Context,
    label: &str,
    choices: &[Choice],
    model: Option<String>,
    prompt: String,
    options: Options,
) -> Result<Value> {
    let raw = match model {
        Some(value) if !value.is_empty() => value,
        _ if !ctx.json && io::stdin().is_terminal() => prompt_choice(label, choices)?,
        _ => String::new(),
    };
    let index = choice_index(choices, &raw);
    let choice = &choices[index];
    let has_images = !options.image.is_empty();
    if !ctx.json {
        if label == "图片" && index == 2 && has_images {
            eprintln!("悠船模型暂时不支持图生图，我帮你用全能图片PRO来处理。");
        } else if label == "视频" {
            eprintln!("开始用 {} 生成视频，一般需要几分钟，请稍等。", choice.name);
        }
    }
    let id = if has_images {
        choice.image
    } else {
        choice.text
    };
    Model::Run {
        endpoint: Some(id.into()),
        task: None,
        input: Input {
            prompt: Some(prompt),
            options,
            ..Input::default()
        },
    }
    .run(ctx)
}
