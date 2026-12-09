! SPDX-License-Identifier: AGPL-3.0-or-later (original WOMBATVI code)
! TEXTURE.NUKE P0.1: element properties of guest texture formats, by DXGI
! format number. The single native authority for the host element size
! (`crates/wombatvi-gpu/src/resource.rs` `element`) and the console plane
! layout (`crates/wombatvi-formats/src/texture.rs` `format`, pinned to this
! table by a differential test). Deterministic table lookup only: no I/O,
! no allocation. C ABI in texture_format.h; fixture texture_format_check.cpp.
!
! out(1) host bytes per element, out(2) texels per element edge (1 or 4),
! out(3) bytes per element of the console's first plane (0: the console
! layout library has no layout for the format), out(4) 1 when the console
! keeps stencil in a separate 1-byte plane.
! The two sizes differ on purpose for depth/stencil: the host holds
! D32_S8X24 as 8 bytes and the console's 16-bit depth + 8-bit stencil
! (118-120) as 3 bytes per texel; the console lays out a 4- or 2-byte depth
! plane plus a stencil plane.
module wombatvi_texture_format
    use, intrinsic :: iso_c_binding, only: c_int32_t
    implicit none
    private
    public :: wtf_format_c

contains

    integer(c_int32_t) function wtf_format_c(dxgi, out) bind(c, name='wombatvi_wtl_format_v1')
        !GCC$ ATTRIBUTES DLLEXPORT :: wtf_format_c
        integer(c_int32_t), value :: dxgi
        integer(c_int32_t), intent(out) :: out(4)
        wtf_format_c = 0
        select case (dxgi)
        case (1:4)
            out = [16, 1, 16, 0]
        case (5:8)
            out = [12, 1, 0, 0]
        case (9:18)
            out = [8, 1, 8, 0]
        case (19:22)
            out = [8, 1, 4, 1]
        case (23:43, 67, 87:93, 116, 117)
            out = [4, 1, 4, 0]
        case (44:47)
            out = [4, 1, 4, 1]
        case (189, 191)
            out = [4, 1, 0, 0]
        case (118:120)
            out = [3, 1, 2, 1]
        case (48:59, 85, 86, 115)
            out = [2, 1, 2, 0]
        case (68, 69)
            out = [2, 1, 0, 0]
        case (60:65)
            out = [1, 1, 1, 0]
        case (190)
            out = [1, 1, 0, 0]
        case (70:72, 79:81)
            out = [8, 4, 8, 0]
        case (73:78, 82:84, 94:99)
            out = [16, 4, 16, 0]
        case default
            out = 0
            wtf_format_c = -1
        end select
    end function
end module
