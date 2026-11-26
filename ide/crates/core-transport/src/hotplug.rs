use crate::{ProbeDescriptor, SerialPortDescriptor};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum HotPlugEvent {
    ProbeConnected(ProbeDescriptor),
    ProbeDisconnected(String),
    SerialPortConnected(SerialPortDescriptor),
    SerialPortDisconnected(String),
}

#[derive(Debug, Default, Clone)]
pub struct HotPlugTracker {
    known_probes: HashSet<String>,
    known_ports: HashSet<String>,
}

impl HotPlugTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Evaluates probe delta changes
    pub fn update_probes(&mut self, current: &[ProbeDescriptor]) -> Vec<HotPlugEvent> {
        let mut events = Vec::new();
        let current_ids: HashSet<String> = current.iter().map(|p| p.identifier.clone()).collect();

        // Check newly arrived
        for probe in current {
            if !self.known_probes.contains(&probe.identifier) {
                events.push(HotPlugEvent::ProbeConnected(probe.clone()));
            }
        }

        // Check disconnected
        for id in &self.known_probes {
            if !current_ids.contains(id) {
                events.push(HotPlugEvent::ProbeDisconnected(id.clone()));
            }
        }

        self.known_probes = current_ids;
        events
    }

    /// Evaluates serial port delta changes
    pub fn update_ports(&mut self, current: &[SerialPortDescriptor]) -> Vec<HotPlugEvent> {
        let mut events = Vec::new();
        let current_names: HashSet<String> = current.iter().map(|p| p.port_name.clone()).collect();

        // Check newly arrived
        for port in current {
            if !self.known_ports.contains(&port.port_name) {
                events.push(HotPlugEvent::SerialPortConnected(port.clone()));
            }
        }

        // Check disconnected
        for name in &self.known_ports {
            if !current_names.contains(name) {
                events.push(HotPlugEvent::SerialPortDisconnected(name.clone()));
            }
        }

        self.known_ports = current_names;
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ProbeType;

    #[test]
    fn test_hotplug_delta() {
        let mut tracker = HotPlugTracker::new();

        let probe_a = ProbeDescriptor {
            probe_type: ProbeType::StLinkV3,
            identifier: "stlink-1".into(),
            serial_number: None,
            description: "ST-LINK".into(),
            requires_driver_fix: false,
        };

        // First scan: arrived
        let events = tracker.update_probes(std::slice::from_ref(&probe_a));
        assert_eq!(events.len(), 1);
        match &events[0] {
            HotPlugEvent::ProbeConnected(p) => assert_eq!(p.identifier, "stlink-1"),
            _ => panic!("Expected ProbeConnected"),
        }

        // Second scan with same list: no events
        let events_same = tracker.update_probes(std::slice::from_ref(&probe_a));
        assert!(events_same.is_empty());

        // Third scan with empty list: disconnected
        let events_disc = tracker.update_probes(&[]);
        assert_eq!(events_disc.len(), 1);
        match &events_disc[0] {
            HotPlugEvent::ProbeDisconnected(id) => assert_eq!(id, "stlink-1"),
            _ => panic!("Expected ProbeDisconnected"),
        }
    }
}
