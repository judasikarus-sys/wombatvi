/* SPDX-License-Identifier: GPL-3.0-or-later */
/* Leaf scan, Windows x64 and SysV AMD64. Only volatile registers. */
.text
.globl wombatvi_desc_scan_amd64
#ifndef _WIN32
.type wombatvi_desc_scan_amd64,@function
#endif
wombatvi_desc_scan_amd64:
#ifdef _WIN32
    /* rcx=p, rdx=n, r8=value */
    movq %rcx, %r10
    movq %rdx, %r11
    movq %r8, %r9
#else
    movq %rdi, %r10
    movq %rsi, %r11
    movq %rdx, %r9
#endif
    xor %eax, %eax
    vmovq %r9, %xmm0
    vpbroadcastq %xmm0, %ymm0
.Lvector:
    movq %r11, %rcx
    subq %rax, %rcx
    cmpq $4, %rcx
    jb .Ltail
    vpcmpeqq (%r10,%rax,8), %ymm0, %ymm1
    vmovmskpd %ymm1, %edx
    cmp $15, %edx
    jne .Lfound
    addq $4, %rax
    jmp .Lvector
.Lfound:
    xor $15, %edx
    bsf %edx, %edx
    addq %rdx, %rax
    jmp .Ldone
.Ltail:
    cmpq %r11, %rax
    jae .Ldone
    cmpq %r9, (%r10,%rax,8)
    jne .Ldone
    incq %rax
    jmp .Ltail
.Ldone:
    vzeroupper
    ret
#ifndef _WIN32
.size wombatvi_desc_scan_amd64, .-wombatvi_desc_scan_amd64
.section .rodata
#else
.section .rdata,"dr"
#endif
.moogsays:
.asciz "rake loves it"
#ifndef _WIN32
.section .note.GNU-stack,"",@progbits
#endif
