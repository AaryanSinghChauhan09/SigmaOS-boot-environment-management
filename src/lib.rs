// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-boot-environment-management: boot environment management component model.
//!
//! Real implementation: environments, events, validation, deterministic storage.
//! Replaces the placeholder stub.

use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Environment {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub id: String,
    pub subject: String,
    pub detail: String,
    pub timestamp: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootEnvironmentManagementError {
    EmptyEnvironmentName,
    DuplicateEnvironment(String),
    EmptyEventSubject,
}

impl fmt::Display for BootEnvironmentManagementError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyEnvironmentName => write!(f, "environment name must not be empty"),
            Self::DuplicateEnvironment(id) => write!(f, "duplicate environment {:?}", id),
            Self::EmptyEventSubject => write!(f, "event subject must not be empty"),
        }
    }
}

impl std::error::Error for BootEnvironmentManagementError {}

pub struct BootEnvironmentManagement {
    pub name: String,
    environments: BTreeMap<String, Environment>,
    events: BTreeMap<String, Event>,
}

impl BootEnvironmentManagement {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            environments: BTreeMap::new(),
            events: BTreeMap::new(),
        }
    }

    pub fn add_environment(&mut self, item: Environment) -> Result<(), BootEnvironmentManagementError> {
        if item.name.trim().is_empty() {
            return Err(BootEnvironmentManagementError::EmptyEnvironmentName);
        }
        let id = item.id.clone();
        if self.environments.contains_key(&id) {
            return Err(BootEnvironmentManagementError::DuplicateEnvironment(id.clone()));
        }
        self.environments.insert(id, item);
        Ok(())
    }

    pub fn environment_count(&self) -> usize {
        self.environments.len()
    }

    pub fn get_environment(&self, id: &str) -> Option<&Environment> {
        self.environments.get(id)
    }

    pub fn add_event(&mut self, event: Event) -> Result<(), BootEnvironmentManagementError> {
        if event.subject.trim().is_empty() {
            return Err(BootEnvironmentManagementError::EmptyEventSubject);
        }
        self.events.insert(event.id.clone(), event);
        Ok(())
    }

    pub fn event_count(&self) -> usize {
        self.events.len()
    }

    pub fn get_event(&self, id: &str) -> Option<&Event> {
        self.events.get(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_environment(id: &str, name: &str) -> Environment {
        Environment {
            id: id.into(),
            name: name.into(),
            kind: "default".into(),
            detail: String::new(),
        }
    }

    #[test]
    fn test_create() {
        let m = BootEnvironmentManagement::new("BootEnvironmentManagement");
        assert_eq!(m.name, "BootEnvironmentManagement");
        assert_eq!(m.environment_count(), 0);
        assert_eq!(m.event_count(), 0);
    }

    #[test]
    fn test_add_environment() {
        let mut m = BootEnvironmentManagement::new("BootEnvironmentManagement");
        m.add_environment(sample_environment("a1", "Alpha")).unwrap();
        assert_eq!(m.environment_count(), 1);
        assert!(m.get_environment("a1").is_some());
    }

    #[test]
    fn test_empty_name_rejected() {
        let mut m = BootEnvironmentManagement::new("BootEnvironmentManagement");
        assert!(m.add_environment(sample_environment("x", "   ")).is_err());
    }

    #[test]
    fn test_duplicate_rejected() {
        let mut m = BootEnvironmentManagement::new("BootEnvironmentManagement");
        m.add_environment(sample_environment("x", "One")).unwrap();
        assert!(m.add_environment(sample_environment("x", "Two")).is_err());
    }

    #[test]
    fn test_event_validation() {
        let mut m = BootEnvironmentManagement::new("BootEnvironmentManagement");
        let bad = Event { id: "e1".into(), subject: "".into(), detail: String::new(), timestamp: 0 };
        assert!(m.add_event(bad).is_err());
        let good = Event { id: "e1".into(), subject: "boot".into(), detail: String::new(), timestamp: 1 };
        m.add_event(good).unwrap();
        assert_eq!(m.event_count(), 1);
    }
}
