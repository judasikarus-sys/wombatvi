/* SPDX-License-Identifier: AGPL-3.0-or-later */
/* Windows AMD64: RCX=output, RDX=input, R8=count. Leaf, volatile registers only.
 * Input fields have already been checked by the C++ wrapper. No overreads. */
.intel_syntax noprefix
.text
.globl wombatvi_dxr_pack_amd64_v1
#ifdef _WIN32
.def wombatvi_dxr_pack_amd64_v1; .scl 2; .type 32; .endef
#else
.type wombatvi_dxr_pack_amd64_v1,@function
#endif
.p2align 4
wombatvi_dxr_pack_amd64_v1:
    test r8, r8
    jz .Ldone
    vmovdqu xmm5, XMMWORD PTR [rip+.Lshifts]
.Lpack:
    vmovups ymm0, YMMWORD PTR [rdx]
    vmovups xmm1, XMMWORD PTR [rdx+32]
    vmovups YMMWORD PTR [rcx], ymm0
    vmovups XMMWORD PTR [rcx+32], xmm1
    vmovdqu xmm2, XMMWORD PTR [rdx+48]
    vpsllvd xmm2, xmm2, xmm5
    vpshufd xmm3, xmm2, 0xb1
    vpor xmm2, xmm2, xmm3
    vpshufd xmm2, xmm2, 0x88
    vmovq QWORD PTR [rcx+48], xmm2
    mov rax, QWORD PTR [rdx+64]
    mov QWORD PTR [rcx+56], rax
    add rdx, 72
    add rcx, 64
    dec r8
    jnz .Lpack
.Ldone:
    vzeroupper
    ret
#ifndef _WIN32
.size wombatvi_dxr_pack_amd64_v1, .-wombatvi_dxr_pack_amd64_v1
.section .rodata
#else
.section .rdata,"dr"
#endif
.p2align 4
.Lshifts:
    .long 0, 24, 0, 24
.Lrake:
    .asciz "rake loves it"
#ifndef _WIN32
.section .note.GNU-stack,"",@progbits
#endif
