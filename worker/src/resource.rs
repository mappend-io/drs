use anyhow::Result;
use std::sync::Arc;
use std::sync::Mutex;

#[derive(Clone, Debug)]
pub struct ResourcePool {
    pub available_vcpu: i32,
    pub available_mem_mb: i32,
    pub _total_vcpu: i32,
    pub _total_mem_mb: i32,
}

fn total_memory_mb() -> std::io::Result<u64> {
    let meminfo = std::fs::read_to_string("/proc/meminfo")?;
    let line = meminfo
        .lines()
        .find(|l| l.starts_with("MemTotal:"))
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "MemTotal not found"))?;

    // Format is "MemTotal:       12345678 kB"
    let kb: u64 = line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, "failed to parse MemTotal")
        })?;

    Ok(kb / 1024)
}

impl ResourcePool {
    pub fn new(mem_mb_reservation: i32, cpu_reservation: i32) -> Result<Self> {
        let mut total_mem_mb = total_memory_mb()? as i32;
        let mut total_vcpu = std::thread::available_parallelism()?.get() as i32;

        // TODO: make sure not to go to/below 0
        total_mem_mb -= mem_mb_reservation;
        total_vcpu -= cpu_reservation;

        Ok(ResourcePool {
            available_mem_mb: total_mem_mb,
            available_vcpu: total_vcpu,
            _total_mem_mb: total_mem_mb,
            _total_vcpu: total_vcpu,
        })
    }

    pub fn has_availability(&self) -> bool {
        self.available_mem_mb > 0 && self.available_vcpu > 0
    }
}

/// An RAII holder for acquire a lease on compute resources from a fixed budget.
/// On drop, the resources will be returned to the pool for reuse.
#[derive(Clone, Debug)]
pub struct ResourceLease {
    resources: Arc<Mutex<ResourcePool>>,
    vcpu: i32,
    mem_mb: i32,
}

impl ResourceLease {
    pub fn new(resources: Arc<Mutex<ResourcePool>>, vcpu: i32, mem_mb: i32) -> Self {
        {
            let mut pool = resources.lock().unwrap();
            pool.available_vcpu -= vcpu;
            pool.available_mem_mb -= mem_mb;
        }

        Self {
            resources,
            vcpu,
            mem_mb,
        }
    }
}

impl Drop for ResourceLease {
    fn drop(&mut self) {
        // Use if let Ok() just in case the main thread panicked and poisoned the mutex
        if let Ok(mut pool) = self.resources.lock() {
            pool.available_vcpu += self.vcpu;
            pool.available_mem_mb += self.mem_mb;
        }
    }
}
