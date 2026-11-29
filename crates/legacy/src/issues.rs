use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Blocking,
    Skipped,
    Adjusted,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Blocking => "MENGHAMBAT",
            Severity::Skipped => "DILEWATI",
            Severity::Adjusted => "DISESUAIKAN",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub severity: Severity,
    pub table: &'static str,
    pub legacy_id: i64,
    pub reason: String,
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} #{}: {}",
            self.severity.label(),
            self.table,
            self.legacy_id,
            self.reason
        )
    }
}

#[derive(Debug, Default, Clone)]
pub struct IssueLog(Vec<Issue>);

impl IssueLog {
    pub fn blocking(&mut self, table: &'static str, legacy_id: i64, reason: impl Into<String>) {
        self.push(Severity::Blocking, table, legacy_id, reason);
    }

    pub fn skipped(&mut self, table: &'static str, legacy_id: i64, reason: impl Into<String>) {
        self.push(Severity::Skipped, table, legacy_id, reason);
    }

    pub fn adjusted(&mut self, table: &'static str, legacy_id: i64, reason: impl Into<String>) {
        self.push(Severity::Adjusted, table, legacy_id, reason);
    }

    pub fn has_blocking(&self) -> bool {
        self.0
            .iter()
            .any(|issue| issue.severity == Severity::Blocking)
    }

    pub fn count(&self, severity: Severity) -> usize {
        self.0
            .iter()
            .filter(|issue| issue.severity == severity)
            .count()
    }

    pub fn sorted(&self) -> Vec<Issue> {
        let mut issues = self.0.clone();
        issues.sort_by(|a, b| {
            (a.severity, a.table, a.legacy_id).cmp(&(b.severity, b.table, b.legacy_id))
        });
        issues
    }

    pub fn iter(&self) -> impl Iterator<Item = &Issue> {
        self.0.iter()
    }

    fn push(
        &mut self,
        severity: Severity,
        table: &'static str,
        legacy_id: i64,
        reason: impl Into<String>,
    ) {
        self.0.push(Issue {
            severity,
            table,
            legacy_id,
            reason: reason.into(),
        });
    }
}
