use anyhow::Result;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuSetDescriptor {
    pub id: u32, pub group: u16, pub logical_processor_index: u8, pub core_index: u8,
    pub last_level_cache_index: u8, pub numa_node_index: u8, pub efficiency_class: u8,
}

#[derive(Debug, Clone, Default)]
pub struct CpuTopologyPlan {
    pub is_hybrid_intel_like: bool, pub is_multi_ccd_cache: bool,
    pub player_cpu_sets: Vec<Vec<u32>>, pub support_cpu_sets: Vec<u32>,
}

#[cfg(windows)]
pub fn query_system_cpu_sets() -> Result<Vec<CpuSetDescriptor>> {
    use std::mem::size_of;
    use windows::Win32::Foundation::{GetLastError, ERROR_INSUFFICIENT_BUFFER};
    use windows::Win32::System::SystemInformation::{CpuSetInformation, GetSystemCpuSetInformation, SYSTEM_CPU_SET_INFORMATION};
    let mut bytes: u32 = 0;
    if !unsafe { GetSystemCpuSetInformation(None, 0, &mut bytes, None, Some(0)) }.as_bool() {
        if unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER { anyhow::bail!("GetSystemCpuSetInformation falló"); }
    }
    if bytes == 0 { return Ok(Vec::new()); }
    let mut buf = vec![0u64; (bytes as usize).div_ceil(8).max(1)];
    if !unsafe { GetSystemCpuSetInformation(Some(buf.as_mut_ptr().cast::<SYSTEM_CPU_SET_INFORMATION>()), bytes, &mut bytes, None, Some(0)) }.as_bool() {
        anyhow::bail!("GetSystemCpuSetInformation datos falló");
    }
    let (mut out, mut off, total, base) = (Vec::new(), 0usize, bytes as usize, buf.as_ptr().cast::<u8>());
    while off + size_of::<SYSTEM_CPU_SET_INFORMATION>() <= total {
        let info = unsafe { &*base.add(off).cast::<SYSTEM_CPU_SET_INFORMATION>() };
        if info.Size == 0 || off + info.Size as usize > total { break; }
        if info.Type == CpuSetInformation {
            let s = unsafe { &info.Anonymous.CpuSet };
            out.push(CpuSetDescriptor { id: s.Id, group: s.Group, logical_processor_index: s.LogicalProcessorIndex, core_index: s.CoreIndex, last_level_cache_index: s.LastLevelCacheIndex, numa_node_index: s.NumaNodeIndex, efficiency_class: s.EfficiencyClass });
        }
        off += info.Size as usize;
    }
    Ok(out)
}
#[cfg(not(windows))]
pub fn query_system_cpu_sets() -> Result<Vec<CpuSetDescriptor>> { Ok(Vec::new()) }

pub fn build_topology_plan(sets: &[CpuSetDescriptor], players: usize) -> CpuTopologyPlan {
    if sets.is_empty() || players == 0 { return CpuTopologyPlan::default(); }
    let max_eff = sets.iter().map(|s| s.efficiency_class).max().unwrap_or(0);
    let min_eff = sets.iter().map(|s| s.efficiency_class).min().unwrap_or(0);
    let fast: Vec<&CpuSetDescriptor> = sets.iter().filter(|s| s.efficiency_class == max_eff).collect();
    let eff: Vec<u32> = sets.iter().filter(|s| s.efficiency_class < max_eff).map(|s| s.id).collect();
    let mut l3: BTreeMap<(u16, u8), Vec<u32>> = BTreeMap::new();
    for s in &fast { l3.entry((s.group, s.last_level_cache_index)).or_default().push(s.id); }
    let clusters: Vec<Vec<u32>> = l3.into_values().collect();
    let mut psets = vec![Vec::new(); players];
    if clusters.len() >= 2 && players >= 2 {
        for (i, slot) in psets.iter_mut().enumerate() { *slot = clusters[i % clusters.len()].clone(); }
    } else {
        let ids: Vec<u32> = fast.iter().map(|s| s.id).collect();
        let chunk = (ids.len() / players).max(1);
        for (i, slot) in psets.iter_mut().enumerate() {
            let st = i * chunk;
            let en = if i + 1 == players { ids.len() } else { ((i + 1) * chunk).min(ids.len()) };
            *slot = if st < ids.len() { ids[st..en].to_vec() } else { ids.clone() };
        }
    }
    let support = if !eff.is_empty() { eff } else if clusters.len() >= 2 { clusters.last().cloned().unwrap_or_default() } else { sets.iter().rev().take(2).map(|s| s.id).collect() };
    CpuTopologyPlan { is_hybrid_intel_like: max_eff > min_eff, is_multi_ccd_cache: clusters.len() >= 2, player_cpu_sets: psets, support_cpu_sets: support }
}

#[cfg(windows)]
pub fn apply_cpu_sets_to_pid(pid: u32, ids: &[u32]) -> Result<()> {
    if ids.is_empty() { return Ok(()); }
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, SetProcessDefaultCpuSets, PROCESS_SET_LIMITED_INFORMATION};
    let h = unsafe { OpenProcess(PROCESS_SET_LIMITED_INFORMATION, false, pid) }?;
    let ok = unsafe { SetProcessDefaultCpuSets(h, Some(ids)) };
    unsafe { let _ = CloseHandle(h); }
    if !ok.as_bool() { anyhow::bail!("SetProcessDefaultCpuSets falló"); }
    Ok(())
}
#[cfg(not(windows))]
pub fn apply_cpu_sets_to_pid(_pid: u32, _ids: &[u32]) -> Result<()> { Ok(()) }

#[cfg(windows)]
pub fn apply_cpu_sets_to_current_process(ids: &[u32]) -> Result<()> {
    use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessDefaultCpuSets};
    let slice = if ids.is_empty() { None } else { Some(ids) };
    if !unsafe { SetProcessDefaultCpuSets(GetCurrentProcess(), slice) }.as_bool() { anyhow::bail!("SetProcessDefaultCpuSets current falló"); }
    Ok(())
}
#[cfg(not(windows))]
pub fn apply_cpu_sets_to_current_process(_ids: &[u32]) -> Result<()> { Ok(()) }
