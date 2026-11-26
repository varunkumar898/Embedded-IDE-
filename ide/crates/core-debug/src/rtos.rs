use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RtosKind {
    Baremetal,
    FreeRtos,
    Embassy,
    Zephyr,
    ThreadX,
}

impl RtosKind {
    pub fn description(&self) -> &'static str {
        match self {
            Self::Baremetal => "Bare-metal (Super-loop)",
            Self::FreeRtos => "FreeRTOS Kernel",
            Self::Embassy => "Embassy (Rust Async Executor)",
            Self::Zephyr => "Zephyr RTOS",
            Self::ThreadX => "Eclipse ThreadX (Azure RTOS)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskState {
    Running,
    Ready,
    Blocked,
    Suspended,
}

impl TaskState {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Running => "RUNNING",
            Self::Ready => "READY",
            Self::Blocked => "BLOCKED",
            Self::Suspended => "SUSPENDED",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RtosTask {
    pub id: u32,
    pub name: String,
    pub priority: u32,
    pub state: TaskState,
    pub stack_base: u32,
    pub stack_high_watermark: u32, // bytes remaining before overflow
    pub stack_size_bytes: u32,
    pub cpu_usage_pct: f32,
}

impl RtosTask {
    pub fn stack_used_bytes(&self) -> u32 {
        self.stack_size_bytes
            .saturating_sub(self.stack_high_watermark)
    }

    pub fn stack_used_percentage(&self) -> f32 {
        if self.stack_size_bytes > 0 {
            ((self.stack_used_bytes() as f32) / (self.stack_size_bytes as f32)) * 100.0_f32
        } else {
            0.0_f32
        }
    }
}

pub struct RtosInspector;

impl RtosInspector {
    /// Generates sample FreeRTOS task list for embedded targets
    pub fn sample_freertos_tasks() -> Vec<RtosTask> {
        vec![
            RtosTask {
                id: 1,
                name: "Tmr Svc".into(),
                priority: 3,
                state: TaskState::Blocked,
                stack_base: 0x20002800,
                stack_high_watermark: 384,
                stack_size_bytes: 512,
                cpu_usage_pct: 0.8,
            },
            RtosTask {
                id: 2,
                name: "MainTask".into(),
                priority: 2,
                state: TaskState::Running,
                stack_base: 0x20003000,
                stack_high_watermark: 1024,
                stack_size_bytes: 2048,
                cpu_usage_pct: 42.5,
            },
            RtosTask {
                id: 3,
                name: "SensorTask".into(),
                priority: 2,
                state: TaskState::Ready,
                stack_base: 0x20003800,
                stack_high_watermark: 512,
                stack_size_bytes: 1024,
                cpu_usage_pct: 18.2,
            },
            RtosTask {
                id: 4,
                name: "CommTask".into(),
                priority: 1,
                state: TaskState::Blocked,
                stack_base: 0x20004000,
                stack_high_watermark: 896,
                stack_size_bytes: 1536,
                cpu_usage_pct: 8.4,
            },
            RtosTask {
                id: 5,
                name: "IDLE".into(),
                priority: 0,
                state: TaskState::Ready,
                stack_base: 0x20002000,
                stack_high_watermark: 256,
                stack_size_bytes: 512,
                cpu_usage_pct: 30.1,
            },
        ]
    }

    /// Generates sample Embassy (Rust Async) task list
    pub fn sample_embassy_tasks() -> Vec<RtosTask> {
        vec![
            RtosTask {
                id: 1,
                name: "executor_main".into(),
                priority: 1,
                state: TaskState::Running,
                stack_base: 0x20001000,
                stack_high_watermark: 2048,
                stack_size_bytes: 4096,
                cpu_usage_pct: 45.0,
            },
            RtosTask {
                id: 2,
                name: "usb_net_task".into(),
                priority: 1,
                state: TaskState::Ready,
                stack_base: 0x20002000,
                stack_high_watermark: 1536,
                stack_size_bytes: 2048,
                cpu_usage_pct: 22.5,
            },
            RtosTask {
                id: 3,
                name: "blinker_task".into(),
                priority: 0,
                state: TaskState::Blocked,
                stack_base: 0x20002800,
                stack_high_watermark: 896,
                stack_size_bytes: 1024,
                cpu_usage_pct: 2.5,
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rtos_stack_metrics() {
        let task = RtosTask {
            id: 1,
            name: "Test".into(),
            priority: 1,
            state: TaskState::Running,
            stack_base: 0x20000000,
            stack_high_watermark: 256,
            stack_size_bytes: 1024,
            cpu_usage_pct: 10.0,
        };
        assert_eq!(task.stack_used_bytes(), 768);
        assert_eq!(task.stack_used_percentage(), 75.0);
    }
}
