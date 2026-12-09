/* SPDX-License-Identifier: AGPL-3.0-or-later */
/* Leaf Win64 / SysV. Only volatile registers. No stack changes. */
.intel_syntax noprefix
.text
.globl wb_diff64_asm
#ifndef _WIN32
.type wb_diff64_asm,@function
#endif
wb_diff64_asm:
#ifdef _WIN32
    mov r8,rcx
    mov r9,rdx
#else
    mov r8,rdi
    mov r9,rsi
#endif
    xor eax,eax
    xor ecx,ecx
.Ldiff:
    vmovdqu ymm0,[r8]
    vpcmpeqd ymm0,ymm0,[r9]
    vmovmskps edx,ymm0
    xor edx,255
    shl rdx,cl
    or rax,rdx
    add r8,32
    add r9,32
    add ecx,8
    cmp ecx,64
    jb .Ldiff
    vzeroupper
    ret
#ifndef _WIN32
.size wb_diff64_asm,.-wb_diff64_asm
#endif
.globl wb_parts_asm
#ifndef _WIN32
.type wb_parts_asm,@function
#endif
wb_parts_asm:
#ifdef _WIN32
    mov r8,rcx
    mov r9,rdx
#else
    mov r8,rdi
    mov r9,rsi
#endif
    /* Bias by sign bit to compare unsigned generations with signed vpcmpgtq. */
    mov rax,0x8000000000000000
    vmovq xmm2,rax
    vpbroadcastq ymm2,xmm2
    vmovq xmm1,r9
    vpbroadcastq ymm1,xmm1
    vpxor ymm1,ymm1,ymm2
    xor eax,eax
    xor ecx,ecx
.Lparts:
    vmovdqu ymm0,[r8]
    vpxor ymm0,ymm0,ymm2
    vpcmpgtq ymm0,ymm0,ymm1
    vmovmskpd edx,ymm0
    shl edx,cl
    or eax,edx
    add r8,32
    add ecx,4
    cmp ecx,16
    jb .Lparts
    vzeroupper
    ret
#ifndef _WIN32
.size wb_parts_asm,.-wb_parts_asm
.section .note.GNU-stack,"",@progbits
#endif
