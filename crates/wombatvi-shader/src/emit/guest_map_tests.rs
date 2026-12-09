//! Strict DXIL and GPU check of the same lookup emitted in the live translator.
#![allow(non_upper_case_globals)]
use super::{HostShader, GUEST_MAP_COUNT, SLOT_GUEST_MAP};
use super::bitcode::{Attr, Term};
use super::shader::Shader;
use super::host::{Host, Dispatch, Root, View, Stride};
use crate::HwStage;
#[cfg(wombatvi_desc_shader_test_agility)]
#[unsafe(no_mangle)]
#[used]
static D3D12SDKVersion: u32 = 620;
#[cfg(wombatvi_desc_shader_test_agility)]
#[repr(transparent)]
struct SdkPath(*const std::ffi::c_char);
#[cfg(wombatvi_desc_shader_test_agility)]
unsafe impl Sync for SdkPath {}
#[cfg(wombatvi_desc_shader_test_agility)]
#[unsafe(no_mangle)]
#[used]
static D3D12SDKPath: SdkPath = SdkPath(c".\\D3D12\\".as_ptr());

#[test]
fn desc5bcd_b_gpu_emitter_lookup() {
    let mut s = Shader::new(false);
    s.threads = Some([1,1,1]);
    let c = s.entry;
    // Output is an already physical host UAV. It must never be remapped.
    let output = s.m.i32(3);
    let output = s.heap_handle_at(c, output, false, false, (11 | 0x1000, 0), true);
    for (n, guest) in [0, 606783, 1200000, GUEST_MAP_COUNT-1, u32::MAX].into_iter().enumerate() {
        let guest = s.m.i32(guest);
        let physical = s.guest_map_index(c, guest);
        let input = s.heap_handle_at(c, physical, false, false, (11,0), true);
        let zero = s.m.i32(0);
        let iu = s.m.undef(s.t.i32);
        let mask = s.m.i8(1);
        let align = s.m.i32(4);
        let read = s.op(c, "rawBufferLoad.f32", Attr::ReadOnly, s.t.res_ret, 139,
            &[input,zero,iu,mask,align]);
        let f = s.m.extract(c,read,0);
        let value = s.m.cast(c,super::bitcode::Cast::Bitcast,f,s.t.i32);
        let at = s.m.i32(n as u32*4);
        s.op(c,"rawBufferStore.i32",Attr::NoUnwind,s.t.void,140,
            &[output,at,iu,value,iu,iu,iu,mask,align]);
    }
    s.m.terminate(c,Term::Ret);
    let mut shader = HostShader { stage: HwStage::Cs, dxil: s.finish(), user_data: vec![],
        samplers: vec![], static_samplers: vec![], root_cbvs: vec![],
        root_srvs: vec![SLOT_GUEST_MAP], root_uavs: vec![], root_indexed_views: vec![] };
    let mut validator = super::validator::Validator::load(super::validator::Validator::default_path().as_deref())
        .expect("DXIL validator required; no skip");
    validator.validate(&mut shader.dxil).expect("emitted lookup must validate");
    let (adapter,name,_) = super::host::hardware_adapter().expect("hardware adapter required");
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
    use windows::Win32::Graphics::Direct3D12::{D3D12CreateDevice,ID3D12Device};
    let mut device: Option<ID3D12Device> = None;
    unsafe { D3D12CreateDevice(&adapter,D3D_FEATURE_LEVEL_12_0,&mut device) }.unwrap();
    let host = Host { device: device.unwrap() };
    let (root,pso) = host.compute_pipeline(&shader).expect("SM6.6 pipeline required");
    let mut map = vec![2;GUEST_MAP_COUNT as usize];
    map[0]=0; map[1200000]=1;
    let views = [View::Buffer{data:&[123],stride:Stride::Raw},
        View::Buffer{data:&[456],stride:Stride::Raw},
        View::Buffer{data:&[0],stride:Stride::Raw}, View::RawUav(5)];
    let result = host.dispatch(&root,&pso,&Dispatch { roots:vec![(0,Root::Constants(vec![0])),
        (1,Root::View{srv:true,data:map})], views:&views, samplers:&[], groups:[1,1,1] }).unwrap();
    assert_eq!(result,vec![vec![123,0,456,0,0]]);
    println!("DESC5BCD-B EMITTED GPU LOOKUP PASS adapter={name} high_guest=1200000");
}
