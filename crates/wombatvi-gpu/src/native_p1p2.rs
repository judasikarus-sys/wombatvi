//! Opt-in native snapshot kernels. No guest address, fault handler or D3D12 object crosses the ABI.
use std::sync::OnceLock;
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Run { offset: usize, bytes: usize }
#[link(name="wombatvi_p1p2", kind="raw-dylib")]
unsafe extern "C" {
    fn wb_native_abi() -> u32;
    fn wb_copy_runs(backend:i32,a:*const u8,b:*const u8,len:usize,out:*mut Run,capacity:usize,count:*mut usize)->i32;
    fn wb_watch_parts_since(backend:i32,parts:*const u64,taken:u64)->u16;
    fn wb_watch_note_parts(parts:*mut u64,mask:u16,generation:u64);
}
fn abi() -> bool {
    static OK:OnceLock<bool>=OnceLock::new();
    *OK.get_or_init(|| {
        // SAFETY: no pointers or arguments cross this call.
        let ok=unsafe { wb_native_abi()==1 };
        if !ok { tracing::error!("P1P2 ABI mismatch; keeping Rust paths"); }
        ok
    })
}
pub(crate) fn verify()->bool {
    static ON:OnceLock<bool>=OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::default_on("VICTORY_NATIVE_P1P2_VERIFY"))
}
pub(crate) fn copy_on()->bool {
    static ON:OnceLock<bool>=OnceLock::new();
    *ON.get_or_init(|| crate::switch::on("VICTORY_COPY_NATIVE") && abi())
}
pub(crate) fn watch_on()->bool {
    static ON:OnceLock<bool>=OnceLock::new();
    *ON.get_or_init(|| crate::switch::on("VICTORY_WATCH_NATIVE") && abi())
}
#[cfg(feature="native-texture-scheduler")]
pub(crate) fn texture_on()->bool {
    static ON:OnceLock<bool>=OnceLock::new();
    *ON.get_or_init(|| crate::switch::on("VICTORY_TEXTURE_NATIVE") && abi())
}
thread_local! { static SCRATCH:std::cell::RefCell<Vec<Run>>=const{std::cell::RefCell::new(Vec::new())}; }
pub(crate) fn copy_runs(a:&[u8],b:&[u8],out:&mut Vec<(usize,usize)>)->bool {
    if a.len()!=b.len() || !a.len().is_multiple_of(4) || a.len()<256 || a.len()>1024*1024 { return false; }
    SCRATCH.with(|s| {
        let mut s=s.borrow_mut();
        s.resize(a.len()/4,Run::default());
        let mut count=0;
        // SAFETY: stable slices, output separate and holds one run per dword; no retained pointers.
        let rc=unsafe{wb_copy_runs(1,a.as_ptr(),b.as_ptr(),a.len(),s.as_mut_ptr(),s.len(),&mut count)};
        if rc!=0 || count>s.len(){return false;}
        let mut end=0;
        for r in &s[..count] {
            if r.offset<end || r.offset%4!=0 || r.bytes==0 || r.bytes%4!=0 || r.offset.checked_add(r.bytes).is_none_or(|e| e>a.len()){return false;}
            end=r.offset+r.bytes;
        }
        out.clear();out.extend(s[..count].iter().map(|r|(r.offset,r.bytes)));true
    })
}
pub(crate) fn parts_since(parts:&[u64;16],taken:u64)->u16 {
    // SAFETY: stable array of sixteen generations under the caller's journal lock.
    unsafe{wb_watch_parts_since(1,parts.as_ptr(),taken)}
}
pub(crate) fn note_parts(parts:&mut[u64;16],mask:u16,generation:u64){
    // SAFETY: exclusive array borrow under the caller's existing journal write lock.
    unsafe{wb_watch_note_parts(parts.as_mut_ptr(),mask,generation)}
}
