//! A self-contained HTML report: the results as embedded JSON plus a template
//! that draws the charts in the browser.

use crate::result::BenchmarkResult;

const TEMPLATE: &str = include_str!("report_template.html");

#[derive(Debug, Default)]
pub struct ReportOptions {
    pub title: String,
    /// An HTML fragment placed above the charts, inserted as written
    pub intro_html: Option<String>,
    /// Plain text describing the machine the results came from
    pub machine: Option<String>,
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Renders the report. Result text is embedded as JSON with `<` escaped, so
/// nothing in an operation or database name can close the script element.
pub fn render(results: &[BenchmarkResult], options: &ReportOptions) -> String {
    let data = serde_json::to_string(results)
        .unwrap_or_else(|_| "[]".to_string())
        .replace('<', "\\u003c");

    TEMPLATE
        .replace("__TITLE__", &escape_html(&options.title))
        .replace(
            "__MACHINE__",
            &escape_html(options.machine.as_deref().unwrap_or("").trim()),
        )
        .replace(
            "<!--__INTRO__-->",
            options.intro_html.as_deref().unwrap_or(""),
        )
        .replace("__DATA__", &data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::Timing;
    use std::time::Duration;

    fn result(operation: &str) -> BenchmarkResult {
        BenchmarkResult::new(
            "basic",
            operation,
            "SQLite (memory)",
            Timing {
                durations: vec![Duration::from_millis(5)],
                records: 10,
            },
        )
    }

    #[test]
    fn embeds_results_title_and_machine() {
        let html = render(
            &[result("SELECT ALL")],
            &ReportOptions {
                title: "Run <1>".to_string(),
                intro_html: Some("<p>hello</p>".to_string()),
                machine: Some("cores: 4".to_string()),
            },
        );

        assert!(html.starts_with("<!DOCTYPE html>"));
        assert!(html.contains("<title>Run &lt;1&gt;</title>"));
        assert!(html.contains("\"operation\":\"SELECT ALL\""));
        assert!(html.contains("<p>hello</p>"));
        assert!(html.contains("cores: 4"));
        assert!(!html.contains("__DATA__"));
    }

    #[test]
    fn result_text_cannot_close_the_script_element() {
        let html = render(&[result("</script><b>")], &ReportOptions::default());

        assert!(!html.contains("</script><b>"));
        assert!(html.contains("\\u003c/script>\\u003cb>"));
    }
}
