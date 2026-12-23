//! API-equivalent pricing, USD per 1M tokens.
//!
//! Source: <https://platform.claude.com/docs/en/about-claude/pricing> (checked 2026-12-23).
//!
//! Rules encoded here:
//! - 5-minute cache write = 1.25x input, 1-hour cache write = 2x input.
//! - Cache read multiplier varies per model: 0.025x (Fable/Mythos 5.1+), 0.05x (Opus and
//!   Sonnet 5.5+), 0.1x (everything else).
//! - Fast mode (`usage.speed == "fast"`) uses a higher input/output price (2x on Opus,
//!   2x on Fable 5.2); cache multipliers apply on top of that price.
//! - `inference_geo == "us"` multiplies every category by 1.1 (Claude 4.6+).
//! - Web search is $10 per 1,000 searches, billed in addition to tokens.
//! - Haiku 5.5 has a higher price tier for prompts over 100K tokens (input + cache).

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pricing {
    pub input: f64,
    pub output: f64,
    /// Multiplier on `input` for a cache hit.
    pub cache_read_mult: f64,
    /// Fast-mode (input, output) prices, if the model supports fast mode.
    pub fast: Option<(f64, f64)>,
    /// Haiku 5.5 only: (input, output) once the prompt exceeds 100K tokens.
    pub long_prompt: Option<(f64, f64)>,
    /// False for unknown models, so the UI can flag a cost that is not trustworthy.
    pub known: bool,
}

impl Pricing {
    const fn new(input: f64, output: f64, cache_read_mult: f64) -> Self {
        Pricing { input, output, cache_read_mult, fast: None, long_prompt: None, known: true }
    }
    const fn with_fast(mut self, input: f64, output: f64) -> Self {
        self.fast = Some((input, output));
        self
    }
}

const UNKNOWN: Pricing = Pricing {
    input: 0.0,
    output: 0.0,
    cache_read_mult: 0.0,
    fast: None,
    long_prompt: None,
    known: false,
};

/// Everything a single assistant message billed for.
#[derive(Clone, Copy, Default)]
pub struct Billable {
    pub input: u64,
    pub output: u64,
    pub cache_write_5m: u64,
    pub cache_write_1h: u64,
    pub cache_read: u64,
    pub web_searches: u64,
    pub fast: bool,
    pub us_geo: bool,
}

/// Reduces a model id to its bare name: drops any provider prefix, `[1m]`-style tags and
/// the date/version suffix (`claude-haiku-4-5-20251001` -> `claude-haiku-4-5`).
fn base_id(model: &str) -> String {
    let m = model.to_ascii_lowercase();
    let m = &m[m.find("claude-").unwrap_or(0)..];
    let m = m.split(['[', '@', ':']).next().unwrap_or(m);
    let mut parts: Vec<&str> = m.split('-').collect();
    if let Some(i) = parts
        .iter()
        .position(|p| p.len() == 8 && p.bytes().all(|c| c.is_ascii_digit()))
    {
        parts.truncate(i);
    }
    parts.join("-")
}

/// Exact match on the bare model name, so that a newly released version is reported as
/// unpriced instead of silently inheriting an older version's price.
pub fn lookup(model: &str) -> Pricing {
    match base_id(model).as_str() {
        "claude-fable-5-2" | "claude-mythos-5-2" => {
            Pricing::new(8.0, 40.0, 0.025).with_fast(16.0, 80.0)
        }
        "claude-fable-5-1" | "claude-mythos-5-1" => Pricing::new(10.0, 50.0, 0.025),
        "claude-fable-5" | "claude-mythos-5" => Pricing::new(10.0, 50.0, 0.1),
        "claude-opus-5-6" | "claude-opus-5-5" => {
            Pricing::new(4.0, 20.0, 0.05).with_fast(8.0, 40.0)
        }
        "claude-opus-5" => Pricing::new(5.0, 25.0, 0.1).with_fast(10.0, 50.0),
        "claude-opus-4-8" | "claude-opus-4-7" | "claude-opus-4-6" | "claude-opus-4-5" => {
            Pricing::new(5.0, 25.0, 0.1)
        }
        "claude-opus-4-1" | "claude-opus-4-0" | "claude-opus-4" | "claude-3-opus" => {
            Pricing::new(15.0, 75.0, 0.1)
        }
        "claude-sonnet-5-6" | "claude-sonnet-5-5" => Pricing::new(2.0, 10.0, 0.05),
        "claude-sonnet-5" => Pricing::new(2.0, 10.0, 0.1),
        "claude-sonnet-4-6" | "claude-sonnet-4-5" | "claude-sonnet-4-0" | "claude-sonnet-4"
        | "claude-3-7-sonnet" | "claude-3-5-sonnet" => Pricing::new(3.0, 15.0, 0.1),
        "claude-haiku-5-5" => {
            let mut p = Pricing::new(0.10, 0.50, 0.1);
            p.long_prompt = Some((0.50, 2.50));
            p
        }
        "claude-haiku-4-5" => Pricing::new(1.0, 5.0, 0.1),
        "claude-3-5-haiku" => Pricing::new(0.80, 4.0, 0.1),
        // Unknown: don't guess a price.
        _ => UNKNOWN,
    }
}

/// Cost in USD of one message.
pub fn cost(p: Pricing, b: Billable) -> f64 {
    let (mut input, mut output) = (p.input, p.output);
    if b.fast {
        if let Some((i, o)) = p.fast {
            input = i;
            output = o;
        }
    }
    if let Some((i, o)) = p.long_prompt {
        if b.input + b.cache_read + b.cache_write_5m + b.cache_write_1h > 100_000 {
            input = i;
            output = o;
        }
    }
    let token_cost = (b.input as f64 * input
        + b.output as f64 * output
        + b.cache_write_5m as f64 * input * 1.25
        + b.cache_write_1h as f64 * input * 2.0
        + b.cache_read as f64 * input * p.cache_read_mult)
        / 1_000_000.0;
    let geo = if b.us_geo { 1.1 } else { 1.0 };
    token_cost * geo + b.web_searches as f64 * 0.01
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn current_models_resolve() {
        assert_eq!(lookup("claude-sonnet-5-5").input, 2.0);
        assert_eq!(lookup("claude-sonnet-5-5").cache_read_mult, 0.05);
        assert_eq!(lookup("claude-sonnet-5").cache_read_mult, 0.1);
        assert_eq!(lookup("claude-opus-5-5").output, 20.0);
        assert_eq!(lookup("claude-opus-5").input, 5.0);
        assert_eq!(lookup("claude-opus-4-8").input, 5.0);
        assert_eq!(lookup("claude-opus-4-1-20250805").input, 15.0);
        assert_eq!(lookup("claude-fable-5-2").cache_read_mult, 0.025);
        assert_eq!(lookup("claude-haiku-5-5").input, 0.10);
        assert_eq!(lookup("claude-haiku-4-5-20251001").input, 1.0);
        assert_eq!(lookup("claude-sonnet-4-6").input, 3.0);
        assert_eq!(lookup("claude-sonnet-5-6").cache_read_mult, 0.05);
        assert_eq!(lookup("claude-opus-5-6").input, 4.0);
        assert_eq!(lookup("claude-opus-5-5[1m]").input, 4.0);
        assert_eq!(lookup("claude-sonnet-4-20250514").input, 3.0);
        assert!(!lookup("claude-sonnet-5-9").known);
        assert!(!lookup("<synthetic>").known);
    }

    #[test]
    fn cache_tiers_and_read_multiplier() {
        // Sonnet 5.5: $2 in. 1M 5m-write = 2.50, 1M 1h-write = 4.00, 1M read = 0.10.
        let p = lookup("claude-sonnet-5-5");
        let b = |f: fn(&mut Billable)| {
            let mut x = Billable::default();
            f(&mut x);
            cost(p, x)
        };
        assert!(close(b(|x| x.cache_write_5m = 1_000_000), 2.5));
        assert!(close(b(|x| x.cache_write_1h = 1_000_000), 4.0));
        assert!(close(b(|x| x.cache_read = 1_000_000), 0.10));
        assert!(close(b(|x| x.output = 1_000_000), 10.0));
    }

    #[test]
    fn fast_geo_and_search_modifiers() {
        let p = lookup("claude-opus-5-5");
        let base = Billable { input: 1_000_000, output: 1_000_000, ..Default::default() };
        assert!(close(cost(p, base), 24.0));
        assert!(close(cost(p, Billable { fast: true, ..base }), 48.0));
        assert!(close(cost(p, Billable { us_geo: true, ..base }), 26.4));
        assert!(close(cost(p, Billable { web_searches: 100, ..Default::default() }), 1.0));
        // Fast flag is ignored on models without a fast price.
        let s = lookup("claude-sonnet-5-5");
        assert!(close(cost(s, Billable { fast: true, input: 1_000_000, ..Default::default() }), 2.0));
    }

    #[test]
    fn haiku_5_5_long_prompt_tier() {
        let p = lookup("claude-haiku-5-5");
        let short = Billable { input: 50_000, output: 1_000_000, ..Default::default() };
        let long = Billable { input: 50_000, cache_read: 60_000, output: 1_000_000, ..Default::default() };
        assert!(close(cost(p, short), 0.005 + 0.5));
        // 110K prompt (incl. cache read) => long tier: 50K*0.5 + 60K*0.5*0.1 + 1M*2.5
        assert!(close(cost(p, long), 0.025 + 0.003 + 2.5));
    }
}
