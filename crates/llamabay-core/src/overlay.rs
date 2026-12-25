//! Curated metadata overlay for high-frequency and security-sensitive `llama.cpp` server parameters.
//!
//! Overlay entries strictly enrich parameters that exist in the probed binary's `--help` output.
//! Any parameter not listed here is still automatically surfaced from `--help`.

use serde::{Deserialize, Serialize};

/// Semantic parameter group ordered by usage frequency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupId {
    Core,
    Speculative,
    Sampling,
    Performance,
    Multimodal,
    Api,
    ModelLoading,
    ContextRope,
    ChatReasoning,
    Logging,
    SpecAdvanced,
    SamplingAdvanced,
    OffloadCpu,
    Experimental,
    Other,
}

impl GroupId {
    pub const ALL: &'static [GroupId] = &[
        GroupId::Core,
        GroupId::Speculative,
        GroupId::Sampling,
        GroupId::Performance,
        GroupId::Multimodal,
        GroupId::Api,
        GroupId::ModelLoading,
        GroupId::ContextRope,
        GroupId::ChatReasoning,
        GroupId::Logging,
        GroupId::SpecAdvanced,
        GroupId::SamplingAdvanced,
        GroupId::OffloadCpu,
        GroupId::Experimental,
        GroupId::Other,
    ];

    pub fn i18n_title_key(self) -> &'static str {
        match self {
            GroupId::Core => "group.core",
            GroupId::Speculative => "group.speculative",
            GroupId::Sampling => "group.sampling",
            GroupId::Performance => "group.performance",
            GroupId::Multimodal => "group.multimodal",
            GroupId::Api => "group.api",
            GroupId::ModelLoading => "group.model_loading",
            GroupId::ContextRope => "group.context_rope",
            GroupId::ChatReasoning => "group.chat_reasoning",
            GroupId::Logging => "group.logging",
            GroupId::SpecAdvanced => "group.spec_advanced",
            GroupId::SamplingAdvanced => "group.sampling_advanced",
            GroupId::OffloadCpu => "group.offload_cpu",
            GroupId::Experimental => "group.experimental",
            GroupId::Other => "group.other",
        }
    }

    pub fn i18n_desc_key(self) -> &'static str {
        match self {
            GroupId::Core => "group.core_desc",
            GroupId::Speculative => "group.speculative_desc",
            GroupId::Sampling => "group.sampling_desc",
            GroupId::Performance => "group.performance_desc",
            GroupId::Multimodal => "group.multimodal_desc",
            GroupId::Api => "group.api_desc",
            GroupId::ModelLoading => "group.model_loading_desc",
            GroupId::ContextRope => "group.context_rope_desc",
            GroupId::ChatReasoning => "group.chat_reasoning_desc",
            GroupId::Logging => "group.logging_desc",
            GroupId::SpecAdvanced => "group.spec_advanced_desc",
            GroupId::SamplingAdvanced => "group.sampling_advanced_desc",
            GroupId::OffloadCpu => "group.offload_cpu_desc",
            GroupId::Experimental => "group.experimental_desc",
            GroupId::Other => "group.other_desc",
        }
    }

    pub fn default_expanded(self) -> bool {
        matches!(
            self,
            GroupId::Core | GroupId::Speculative | GroupId::Sampling
        )
    }

    pub fn has_security_warning(self) -> bool {
        matches!(self, GroupId::Experimental)
    }
}

/// UI control kind for a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetKind {
    Text,
    Password,
    Multiline,
    Json,
    Int,
    Float,
    SliderFloat,
    Enum,
    EditableCombo,
    Switch,
    Tristate,
    MultiSelect,
    File,
    Directory,
    TwoValues,
}

/// Whether a parameter is emitted even when equal to its initial value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmitPolicy {
    Always,
    #[default]
    WhenSet,
}

/// Visibility dependency rule: this param is active only if `target_flag` matches one of `any_of`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DependsOn {
    pub flag: &'static str,
    pub any_of: &'static [&'static str],
}

/// Curated metadata overlay matched against any alias of an introspected option.
#[derive(Debug, Clone, Copy)]
pub struct ParamOverlay {
    pub match_flags: &'static [&'static str],
    pub group: GroupId,
    pub order: u16,
    pub i18n_key: Option<&'static str>,
    pub widget: Option<WidgetKind>,
    pub emit: EmitPolicy,
    pub initial: Option<&'static str>,
    pub extra_choices: &'static [&'static str],
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub decimals: u8,
    pub full_width: bool,
    pub secret: bool,
    pub dangerous: bool,
    pub number_list: bool,
    pub depends_on: &'static [DependsOn],
}

const DRAFT_TYPES: &[&str] = &[
    "draft-simple",
    "draft-eagle3",
    "draft-mtp",
    "draft-dflash",
    "draft-dspark",
    "draft-dflash2",
    "draft-lilicorr",
];

const DEPENDS_DRAFT: &[DependsOn] = &[DependsOn {
    flag: "--spec-type",
    any_of: DRAFT_TYPES,
}];

const fn base_overlay(
    match_flags: &'static [&'static str],
    group: GroupId,
    order: u16,
) -> ParamOverlay {
    ParamOverlay {
        match_flags,
        group,
        order,
        i18n_key: None,
        widget: None,
        emit: EmitPolicy::WhenSet,
        initial: None,
        extra_choices: &[],
        min: None,
        max: None,
        step: None,
        decimals: 2,
        full_width: false,
        secret: false,
        dangerous: false,
        number_list: false,
        depends_on: &[],
    }
}

macro_rules! ov {
    ($flags:expr, $group:expr, $order:expr $(, $field:ident : $val:expr )* $(,)?) => {
        ParamOverlay {
            $( $field: $val, )*
            ..base_overlay($flags, $group, $order)
        }
    };
}

/// Curated overlay table for high-frequency and special-handling parameters.
pub const OVERLAYS: &[ParamOverlay] = &[
    // ====== Core ======
    ov!(&["--model", "-m"], GroupId::Core, 10, i18n_key: Some("param.model"), widget: Some(WidgetKind::File), full_width: true),
    ov!(&["--mmproj", "-mm"], GroupId::Core, 20, i18n_key: Some("param.mmproj"), widget: Some(WidgetKind::File), full_width: true),
    ov!(&["--ctx-size", "-c"], GroupId::Core, 30, i18n_key: Some("param.ctx_size"), widget: Some(WidgetKind::Int), emit: EmitPolicy::Always, initial: Some("0"), min: Some(0.0), max: Some(10_000_000.0), step: Some(1024.0)),
    ov!(&["--n-gpu-layers", "--gpu-layers", "-ngl"], GroupId::Core, 40, i18n_key: Some("param.n_gpu_layers"), widget: Some(WidgetKind::EditableCombo), emit: EmitPolicy::Always, initial: Some("auto"), extra_choices: &["auto", "all", "0", "99"]),
    ov!(&["--flash-attn", "-fa"], GroupId::Core, 50, i18n_key: Some("param.flash_attn"), widget: Some(WidgetKind::Enum), emit: EmitPolicy::Always, initial: Some("auto")),
    ov!(&["--reasoning", "-rea"], GroupId::Core, 60, i18n_key: Some("param.reasoning"), widget: Some(WidgetKind::Enum), emit: EmitPolicy::Always, initial: Some("auto")),
    ov!(&["--host"], GroupId::Core, 70, i18n_key: Some("param.host"), widget: Some(WidgetKind::EditableCombo), emit: EmitPolicy::Always, initial: Some("127.0.0.1"), extra_choices: &["127.0.0.1", "0.0.0.0", "::", "localhost"]),
    ov!(&["--port"], GroupId::Core, 80, i18n_key: Some("param.port"), widget: Some(WidgetKind::Int), emit: EmitPolicy::Always, initial: Some("9931"), min: Some(1.0), max: Some(65535.0), step: Some(1.0)),
    ov!(&["--parallel", "-np"], GroupId::Core, 90, i18n_key: Some("param.parallel"), widget: Some(WidgetKind::Int), emit: EmitPolicy::Always, initial: Some("-1"), min: Some(-1.0), max: Some(1024.0), step: Some(1.0)),
    ov!(&["--alias", "-a"], GroupId::Core, 100, i18n_key: Some("param.alias"), widget: Some(WidgetKind::Text)),
    // ====== Speculative ======
    ov!(&["--spec-default"], GroupId::Speculative, 10, i18n_key: Some("param.spec_default"), widget: Some(WidgetKind::Switch)),
    ov!(&["--spec-type"], GroupId::Speculative, 20, i18n_key: Some("param.spec_type"), widget: Some(WidgetKind::MultiSelect), full_width: true),
    ov!(&["--spec-draft-model", "--model-draft", "-md"], GroupId::Speculative, 30, i18n_key: Some("param.model_draft"), widget: Some(WidgetKind::File), full_width: true, depends_on: DEPENDS_DRAFT),
    ov!(&["--spec-draft-hf", "--hf-repo-draft", "-hfd"], GroupId::Speculative, 40, i18n_key: Some("param.hf_repo_draft"), widget: Some(WidgetKind::Text), depends_on: DEPENDS_DRAFT),
    ov!(&["--spec-draft-ngl", "--n-gpu-layers-draft", "--gpu-layers-draft", "-ngld"], GroupId::Speculative, 50, i18n_key: Some("param.gpu_layers_draft"), widget: Some(WidgetKind::EditableCombo), extra_choices: &["auto", "all", "0", "99"], depends_on: DEPENDS_DRAFT),
    ov!(&["--spec-draft-n-max", "--draft-max"], GroupId::Speculative, 60, i18n_key: Some("param.draft_max"), widget: Some(WidgetKind::Int), min: Some(0.0), max: Some(256.0)),
    ov!(&["--spec-draft-n-min", "--draft-min"], GroupId::Speculative, 70, i18n_key: Some("param.draft_min"), widget: Some(WidgetKind::Int), min: Some(0.0), max: Some(256.0)),
    ov!(&["--spec-draft-p-min", "--draft-p-min"], GroupId::Speculative, 80, i18n_key: Some("param.draft_p_min"), widget: Some(WidgetKind::SliderFloat), min: Some(0.0), max: Some(1.0), step: Some(0.05), decimals: 2),
    // ====== Sampling ======
    ov!(&["--temp", "--temperature"], GroupId::Sampling, 10, i18n_key: Some("param.temp"), widget: Some(WidgetKind::SliderFloat), min: Some(0.0), max: Some(2.0), step: Some(0.05), decimals: 2),
    ov!(&["--top-k"], GroupId::Sampling, 20, i18n_key: Some("param.top_k"), widget: Some(WidgetKind::Int), min: Some(0.0), max: Some(1000.0), step: Some(1.0)),
    ov!(&["--top-p"], GroupId::Sampling, 30, i18n_key: Some("param.top_p"), widget: Some(WidgetKind::SliderFloat), min: Some(0.0), max: Some(1.0), step: Some(0.01), decimals: 2),
    ov!(&["--min-p"], GroupId::Sampling, 40, i18n_key: Some("param.min_p"), widget: Some(WidgetKind::SliderFloat), min: Some(0.0), max: Some(1.0), step: Some(0.01), decimals: 2),
    ov!(&["--repeat-penalty"], GroupId::Sampling, 50, i18n_key: Some("param.repeat_penalty"), widget: Some(WidgetKind::SliderFloat), min: Some(0.0), max: Some(2.0), step: Some(0.05), decimals: 2),
    ov!(&["--seed", "-s"], GroupId::Sampling, 60, i18n_key: Some("param.seed"), widget: Some(WidgetKind::Int), min: Some(-1.0)),
    // ====== Performance & Memory ======
    ov!(&["--threads", "-t"], GroupId::Performance, 10, i18n_key: Some("param.threads"), widget: Some(WidgetKind::Int), min: Some(-1.0), max: Some(1024.0)),
    ov!(&["--threads-batch", "-tb"], GroupId::Performance, 20, i18n_key: Some("param.threads_batch"), widget: Some(WidgetKind::Int), min: Some(-1.0), max: Some(1024.0)),
    ov!(&["--batch-size", "-b"], GroupId::Performance, 30, i18n_key: Some("param.batch_size"), widget: Some(WidgetKind::Int), min: Some(1.0)),
    ov!(&["--ubatch-size", "-ub"], GroupId::Performance, 40, i18n_key: Some("param.ubatch_size"), widget: Some(WidgetKind::Int), min: Some(1.0)),
    ov!(&["--cache-type-k", "-ctk"], GroupId::Performance, 50, i18n_key: Some("param.cache_type_k"), widget: Some(WidgetKind::Enum)),
    ov!(&["--cache-type-v", "-ctv"], GroupId::Performance, 60, i18n_key: Some("param.cache_type_v"), widget: Some(WidgetKind::Enum)),
    ov!(&["--device", "-dev"], GroupId::Performance, 70, i18n_key: Some("param.device"), widget: Some(WidgetKind::Text)),
    ov!(&["--split-mode", "-sm"], GroupId::Performance, 80, i18n_key: Some("param.split_mode"), widget: Some(WidgetKind::Enum)),
    ov!(&["--tensor-split", "-ts"], GroupId::Performance, 90, i18n_key: Some("param.tensor_split"), widget: Some(WidgetKind::Text), number_list: true),
    ov!(&["--kv-offload", "-kvo"], GroupId::Performance, 100),
    ov!(&["--cont-batching", "-cb"], GroupId::Performance, 110),
    ov!(&["--warmup"], GroupId::Performance, 120),
    // ====== Offload & CPU Tuning ======
    ov!(&["--fit", "-fit"], GroupId::OffloadCpu, 10, i18n_key: Some("param.fit"), widget: Some(WidgetKind::Enum)),
    ov!(&["--fit-ctx", "-fitc"], GroupId::OffloadCpu, 20, i18n_key: Some("param.fit_ctx"), widget: Some(WidgetKind::Int), min: Some(0.0)),
    ov!(&["--fit-target", "-fitt"], GroupId::OffloadCpu, 30, i18n_key: Some("param.fit_target"), widget: Some(WidgetKind::Text), number_list: true),
    ov!(&["--cpu-moe", "-cmoe"], GroupId::OffloadCpu, 40, i18n_key: Some("param.cpu_moe"), widget: Some(WidgetKind::Switch)),
    ov!(&["--n-cpu-moe", "-ncmoe"], GroupId::OffloadCpu, 50, i18n_key: Some("param.n_cpu_moe"), widget: Some(WidgetKind::Int), min: Some(0.0)),
    ov!(&["--moe-cache-mib"], GroupId::OffloadCpu, 60, i18n_key: Some("param.moe_cache_mib"), widget: Some(WidgetKind::Int), min: Some(0.0)),
    ov!(&["--moe-cache-fit"], GroupId::OffloadCpu, 70, i18n_key: Some("param.moe_cache_fit"), widget: Some(WidgetKind::Switch)),
    // ====== Server & API ======
    ov!(&["--api-key"], GroupId::Api, 10, i18n_key: Some("param.api_key"), widget: Some(WidgetKind::Password), secret: true),
    ov!(&["--models-dir"], GroupId::Api, 20, i18n_key: Some("param.models_dir"), widget: Some(WidgetKind::Directory), full_width: true),
    ov!(&["--models-preset"], GroupId::Api, 30, i18n_key: Some("param.models_preset"), widget: Some(WidgetKind::File), full_width: true),
    ov!(&["--reuse-port"], GroupId::Api, 40, i18n_key: Some("param.reuse_port"), widget: Some(WidgetKind::Switch)),
    // ====== Model Loading & Secrets ======
    ov!(&["--hf-token", "-hft"], GroupId::ModelLoading, 10, i18n_key: Some("param.hf_token"), widget: Some(WidgetKind::Password), secret: true),
    // ====== Chat & Reasoning ======
    ov!(&["--jinja"], GroupId::ChatReasoning, 10, i18n_key: Some("param.jinja")),
    ov!(&["--chat-template"], GroupId::ChatReasoning, 20, i18n_key: Some("param.chat_template"), widget: Some(WidgetKind::Multiline), full_width: true),
    ov!(&["--chat-template-kwargs"], GroupId::ChatReasoning, 30, i18n_key: Some("param.chat_template_kwargs"), widget: Some(WidgetKind::Json), full_width: true),
    // ====== Logging ======
    ov!(&["--log-file"], GroupId::Logging, 10, i18n_key: Some("param.log_file"), widget: Some(WidgetKind::File), full_width: true),
    // ====== Experimental / Sensitive ======
    ov!(&["--agent"], GroupId::Experimental, 10, i18n_key: Some("param.agent"), dangerous: true),
    ov!(&["--tools"], GroupId::Experimental, 20, i18n_key: Some("param.tools"), widget: Some(WidgetKind::MultiSelect), dangerous: true),
    ov!(&["--ui-mcp-proxy"], GroupId::Experimental, 30, i18n_key: Some("param.ui_mcp_proxy"), dangerous: true),
    ov!(&["--mcp-servers-config"], GroupId::Experimental, 40, i18n_key: Some("param.mcp_servers_config"), widget: Some(WidgetKind::File), dangerous: true),
    ov!(&["--mcp-servers-json"], GroupId::Experimental, 50, i18n_key: Some("param.mcp_servers_json"), widget: Some(WidgetKind::Json), dangerous: true, full_width: true),
    ov!(&["--connect-code"], GroupId::Experimental, 60, i18n_key: Some("param.connect_code"), widget: Some(WidgetKind::Password), secret: true, dangerous: true),
    ov!(&["--connect"], GroupId::Experimental, 70, dangerous: true),
];

/// Find a curated overlay matching any flag alias of an introspected parameter.
pub fn find_overlay(flags: &[String]) -> Option<&'static ParamOverlay> {
    OVERLAYS.iter().find(|ov| {
        flags
            .iter()
            .any(|f| ov.match_flags.iter().any(|mf| mf == f))
    })
}

/// Returns true if a flag should be excluded from the parameter form.
pub fn is_excluded_flag(flags: &[String]) -> bool {
    const EXACT: &[&str] = &[
        "--help",
        "--usage",
        "--version",
        "--cache-list",
        "--completion-bash",
        "--list-devices",
        "--defrag-thold",
        "--embd-gemma-default",
    ];
    for f in flags {
        if EXACT.contains(&f.as_str()) {
            return true;
        }
        if f.starts_with("--fim-")
            || f.starts_with("--gpt-oss-")
            || f.starts_with("--vision-gemma-")
        {
            return true;
        }
    }
    false
}

/// Heuristic grouping for introspected parameters that have no explicit overlay entry.
pub fn infer_group(canonical: &str, section: &crate::introspect::UpstreamSection) -> GroupId {
    use crate::introspect::UpstreamSection;

    if canonical.starts_with("--log-") || canonical == "--verbose" || canonical == "--perf" {
        return GroupId::Logging;
    }
    if canonical.starts_with("--mmproj")
        || canonical.starts_with("--image-")
        || canonical.starts_with("--mtmd-")
        || canonical.starts_with("--video-")
        || canonical.starts_with("--media-")
    {
        return GroupId::Multimodal;
    }
    if canonical.starts_with("--rope-")
        || canonical.starts_with("--yarn-")
        || canonical.starts_with("--swa-")
        || canonical.starts_with("--ctx-")
        || canonical.starts_with("--checkpoint-")
        || canonical.starts_with("--kv-unified")
        || canonical.starts_with("--context-shift")
    {
        return GroupId::ContextRope;
    }
    if canonical.starts_with("--lora")
        || canonical.starts_with("--control-vector")
        || canonical.starts_with("--hf-")
        || canonical.starts_with("--model-")
        || canonical.starts_with("--docker-")
        || canonical.starts_with("--override-kv")
        || canonical.starts_with("--shard")
        || canonical.starts_with("--offline")
    {
        return GroupId::ModelLoading;
    }
    if canonical.starts_with("--reasoning")
        || canonical.starts_with("--chat-")
        || canonical.starts_with("--embd")
        || canonical.starts_with("--pooling")
        || canonical.starts_with("--rerank")
        || canonical.starts_with("--prefill-")
        || canonical.starts_with("--skip-chat-")
    {
        return GroupId::ChatReasoning;
    }
    if canonical.starts_with("--cpu-")
        || canonical.starts_with("--prio")
        || canonical.starts_with("--poll")
        || canonical.starts_with("--numa")
        || canonical.starts_with("--moe-")
        || canonical.starts_with("--n-cpu-")
        || canonical.starts_with("--override-tensor")
        || canonical.starts_with("--load-mode")
        || canonical.starts_with("--lazy-mode")
        || canonical.starts_with("--rpc")
        || canonical.starts_with("--fit")
        || canonical.starts_with("--op-offload")
        || canonical.starts_with("--repack")
        || canonical.starts_with("--no-host")
    {
        return GroupId::OffloadCpu;
    }
    if canonical.starts_with("--cors-")
        || canonical.starts_with("--ssl-")
        || canonical.starts_with("--api-")
        || canonical.starts_with("--models-")
        || canonical.starts_with("--service-")
        || canonical.starts_with("--timeout")
        || canonical.starts_with("--sse-")
        || canonical.starts_with("--threads-http")
        || canonical.starts_with("--cache-")
        || canonical.starts_with("--slot")
        || canonical.starts_with("--metrics")
        || canonical.starts_with("--props")
        || canonical.starts_with("--sleep-idle")
        || canonical.starts_with("--path")
        || canonical.starts_with("--tags")
    {
        return GroupId::Api;
    }
    if canonical.starts_with("--ui-")
        || canonical.starts_with("--webui")
        || canonical.starts_with("--no-webui")
        || canonical.starts_with("--mcp-")
        || canonical.starts_with("--tts-")
        || canonical.starts_with("--agent")
        || canonical.starts_with("--tools")
        || canonical.starts_with("--connect")
    {
        return GroupId::Experimental;
    }

    match section {
        UpstreamSection::Sampling => GroupId::SamplingAdvanced,
        UpstreamSection::Speculative => GroupId::SpecAdvanced,
        UpstreamSection::Common => GroupId::Performance,
        UpstreamSection::ExampleSpecific => GroupId::Api,
        UpstreamSection::Custom(_) => GroupId::Other,
    }
}
