use crate::DeviceDefinition;
use core_project::TargetVendor;
use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub struct DeviceFilter {
    pub query_text: Option<String>,
    pub vendor: Option<TargetVendor>,
    pub core: Option<String>,
    pub family: Option<String>,
    pub min_flash_bytes: Option<u64>,
    pub min_ram_bytes: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceSortOrder {
    ReferenceAsc,
    ReferenceDesc,
    FlashSizeDesc,
    RamSizeDesc,
    MaxClockDesc,
}

pub struct DeviceIndex {
    by_vendor: HashMap<TargetVendor, Vec<String>>,
    by_core: HashMap<String, Vec<String>>,
}

impl Default for DeviceIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceIndex {
    pub fn new() -> Self {
        Self {
            by_vendor: HashMap::new(),
            by_core: HashMap::new(),
        }
    }

    pub fn index_device(&mut self, dev: &DeviceDefinition) {
        let part = dev.part_number.clone();
        self.by_vendor
            .entry(dev.vendor)
            .or_default()
            .push(part.clone());

        self.by_core.entry(dev.core.clone()).or_default().push(part);
    }

    pub fn rebuild_index<'a>(&mut self, devices: impl Iterator<Item = &'a DeviceDefinition>) {
        self.by_vendor.clear();
        self.by_core.clear();
        for dev in devices {
            self.index_device(dev);
        }
    }

    pub fn filter<'a>(
        &self,
        all_devices: &'a HashMap<String, DeviceDefinition>,
        filter: &DeviceFilter,
        sort: DeviceSortOrder,
    ) -> Vec<&'a DeviceDefinition> {
        let query_lower = filter.query_text.as_ref().map(|s| s.to_lowercase());

        let mut results: Vec<&'a DeviceDefinition> = all_devices
            .values()
            .filter(|dev| {
                if let Some(v) = filter.vendor {
                    if dev.vendor != v {
                        return false;
                    }
                }

                if let Some(ref q) = query_lower {
                    if !q.is_empty() {
                        let matches_part = dev.part_number.to_lowercase().contains(q);
                        let matches_family = dev.family.to_lowercase().contains(q);
                        let matches_core = dev.core.to_lowercase().contains(q);
                        if !matches_part && !matches_family && !matches_core {
                            return false;
                        }
                    }
                }

                if let Some(ref c) = filter.core {
                    if c != "All Cores" && !dev.core.contains(c) {
                        return false;
                    }
                }

                if let Some(ref f) = filter.family {
                    if !dev.family.eq_ignore_ascii_case(f) {
                        return false;
                    }
                }

                let target = dev.to_target_mcu();

                if let Some(min_flash) = filter.min_flash_bytes {
                    if target.flash_bytes < min_flash {
                        return false;
                    }
                }

                if let Some(min_ram) = filter.min_ram_bytes {
                    if target.ram_bytes < min_ram {
                        return false;
                    }
                }

                true
            })
            .collect();

        match sort {
            DeviceSortOrder::ReferenceAsc => {
                results.sort_by(|a, b| a.part_number.cmp(&b.part_number));
            }
            DeviceSortOrder::ReferenceDesc => {
                results.sort_by(|a, b| b.part_number.cmp(&a.part_number));
            }
            DeviceSortOrder::FlashSizeDesc => {
                results.sort_by(|a, b| {
                    let fa: u64 = a
                        .memory_regions
                        .iter()
                        .filter(|r| r.is_flash)
                        .map(|r| r.length)
                        .sum();
                    let fb: u64 = b
                        .memory_regions
                        .iter()
                        .filter(|r| r.is_flash)
                        .map(|r| r.length)
                        .sum();
                    fb.cmp(&fa)
                });
            }
            DeviceSortOrder::RamSizeDesc => {
                results.sort_by(|a, b| {
                    let ra: u64 = a
                        .memory_regions
                        .iter()
                        .filter(|r| r.is_ram)
                        .map(|r| r.length)
                        .sum();
                    let rb: u64 = b
                        .memory_regions
                        .iter()
                        .filter(|r| r.is_ram)
                        .map(|r| r.length)
                        .sum();
                    rb.cmp(&ra)
                });
            }
            DeviceSortOrder::MaxClockDesc => {
                results.sort_by_key(|a| std::cmp::Reverse(a.default_clock_hz));
            }
        }

        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DeviceDatabase;

    #[test]
    fn test_device_index_filter() {
        let db = DeviceDatabase::new();
        let index = DeviceIndex::new();

        let filter = DeviceFilter {
            query_text: Some("401".into()),
            vendor: Some(TargetVendor::Stm32),
            ..Default::default()
        };

        let results = index.filter(db.devices_map(), &filter, DeviceSortOrder::ReferenceAsc);
        assert!(!results.is_empty());
        assert!(results.iter().any(|d| d.part_number == "STM32F401RE"));
    }

    #[test]
    fn test_device_index_min_flash() {
        let db = DeviceDatabase::new();
        let index = DeviceIndex::new();

        let filter = DeviceFilter {
            min_flash_bytes: Some(1024 * 1024), // 1MB+
            vendor: Some(TargetVendor::Stm32),
            ..Default::default()
        };

        let results = index.filter(db.devices_map(), &filter, DeviceSortOrder::FlashSizeDesc);
        for d in &results {
            let target = d.to_target_mcu();
            assert!(target.flash_bytes >= 1024 * 1024);
        }
    }
}
