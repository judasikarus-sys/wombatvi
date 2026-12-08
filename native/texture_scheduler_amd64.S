/* SPDX-License-Identifier: AGPL-3.0-or-later */
/* GNU assembler, preprocessed for Windows x64 and System V AMD64.
 * No global -mavx2 flag: called only after CPUID/OS support detection.
 * Score >= 0, upload <= transfer budget, local <= local budget.
 * Eight candidates per vector iteration; ascending stable compaction.
 * Only volatile vector registers YMM0-YMM5 are used on Win64.
 */
.intel_syntax noprefix
.text
.globl fox_texture_filter_avx2
#ifdef _WIN32
.def fox_texture_filter_avx2; .scl 2; .type 32; .endef
.seh_proc fox_texture_filter_avx2
#else
.type fox_texture_filter_avx2,@function
#endif
fox_texture_filter_avx2:
#ifdef _WIN32
    mov r10, [rsp+40]
    mov r11, [rsp+48]
    push rdi
    .seh_pushreg rdi
    push rsi
    .seh_pushreg rsi
#endif
    push rbx
#ifdef _WIN32
    .seh_pushreg rbx
#endif
    push r12
#ifdef _WIN32
    .seh_pushreg r12
    .seh_endprologue
    mov edi, ecx
    mov rsi, rdx
    mov rdx, r8
    mov rcx, r9
    mov r8, r10
    mov r9, r11
#endif
    /* Normalized: edi=n, rsi=score, rdx=bytes, rcx=local,
       r8=budget, r9=out. r10=index, eax=count. */
    xor eax,eax
    xor r10d,r10d
    cmp edi,0
    jle .Ldone
    vpbroadcastq ymm4, QWORD PTR [r8]
    vpbroadcastq ymm5, QWORD PTR [r8+8]
    mov r12d,edi
    and r12d,-8
.Lvector:
    cmp r10d,r12d
    jae .Ltail
    vmovups ymm0, YMMWORD PTR [rsi+r10*4]
    vmovmskps r11d,ymm0
    vmovdqu ymm0,YMMWORD PTR [rdx+r10*8]
    vmovdqu ymm1,YMMWORD PTR [rcx+r10*8]
    vpcmpgtq ymm0,ymm0,ymm4
    vpcmpgtq ymm1,ymm1,ymm5
    vpor ymm0,ymm0,ymm1
    vmovmskpd ebx,ymm0
    or r11d,ebx
    vmovdqu ymm0,YMMWORD PTR [rdx+r10*8+32]
    vmovdqu ymm1,YMMWORD PTR [rcx+r10*8+32]
    vpcmpgtq ymm0,ymm0,ymm4
    vpcmpgtq ymm1,ymm1,ymm5
    vpor ymm0,ymm0,ymm1
    vmovmskpd ebx,ymm0
    shl ebx,4
    or r11d,ebx
    xor r11d,255
    jz .Lnext
.Lcompact:
    bsf ebx,r11d
    add ebx,r10d
    mov DWORD PTR [r9+rax*4],ebx
    inc eax
    lea ebx,[r11-1]
    and r11d,ebx
    jnz .Lcompact
.Lnext:
    add r10d,8
    jmp .Lvector
.Ltail:
    cmp r10d,edi
    jae .Ldone
    cmp DWORD PTR [rsi+r10*4],0
    jl .Lskip
    mov rbx,QWORD PTR [rdx+r10*8]
    cmp rbx,QWORD PTR [r8]
    jg .Lskip
    mov rbx,QWORD PTR [rcx+r10*8]
    cmp rbx,QWORD PTR [r8+8]
    jg .Lskip
    mov DWORD PTR [r9+rax*4],r10d
    inc eax
.Lskip:
    inc r10d
    jmp .Ltail
.Ldone:
    vzeroupper
    pop r12
    pop rbx
#ifdef _WIN32
    pop rsi
    pop rdi
#endif
    ret
#ifdef _WIN32
.seh_endproc
#else
.size fox_texture_filter_avx2,.-fox_texture_filter_avx2
.section .note.GNU-stack,"",@progbits
#endif
