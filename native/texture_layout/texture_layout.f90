! SPDX-License-Identifier: GPL-3.0-or-later
! Derived from crates/victory-formats/src/texture.rs (upstream, GPL-3.0-or-later),
! itself a port of AMD's addrlib, which carries this notice:
!
! Copyright (C) 2007-2026 Advanced Micro Devices, Inc. All rights reserved.
! SPDX-License-Identifier: MIT (addrlib, for the placement rules and micro tile patterns)
!
! Permission is hereby granted, free of charge, to any person obtaining a
! copy of this software and associated documentation files (the
! "Software"), to deal in the Software without restriction, including
! without limitation the rights to use, copy, modify, merge, publish,
! distribute, sublicense, and/or sell copies of the Software, and to permit
! persons to whom the Software is furnished to do so, subject to the
! following conditions: the above copyright notice and this permission
! notice shall be included in all copies or substantial portions of the
! Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
! EXPRESS OR IMPLIED.
!
! RT.A3.F: guest texture layout engine (GFX10 addrlib placement, as
! verified in crates/wombatvi-formats/src/texture.rs `Layout`), subresource
! footprints, overlap analysis and exact subresource matching for alias
! copy plans. Deterministic integer computation only: no I/O, no runtime
! library calls, no allocation. C ABI in texture_layout.h.
module wombatvi_texture_layout
    use, intrinsic :: iso_c_binding, only: c_int8_t, c_int32_t, c_int64_t
    use wombatvi_texture_format, only: wtf_format_c
    implicit none
    private
    public :: wtl_available, wtl_layout_c, wtl_layout_batch, wtl_offset_c, wtl_bytes_from_c, wtl_footprint_c, wtl_plan_c
    public :: wtl_detile_c, wtl_detile_check_c, wtl_upload_check_c, wtl_planes_c
    public :: wtl_tile_c, wtl_rx_offset_c, wtl_rx_detile_c, wtl_rx_tile_c, wtl_detile_plan_c

    integer, parameter :: i4 = c_int32_t, i8 = c_int64_t
    integer(i4), parameter :: MAX_MIPS = 16, MAX_EXTENT = 16384
    integer(i4), parameter :: OK = 0, INVALID = -1, UNSUPPORTED = -2, CAPACITY = -3
    integer(i4), parameter :: MATCHED = 1, OUTSIDE = 2, CONFLICT = 3, SUB_UNSUPPORTED = 4
    ! Addressing patterns: none (pipe/bank XOR or MSAA), thin S, thin D,
    ! thick (S and D 3D), linear.
    integer(i4), parameter :: PAT_NONE = -1, PAT_S = 0, PAT_D = 1, PAT_THICK = 2, PAT_LINEAR = 3

    type, bind(c), public :: wtl_desc
        integer(c_int32_t) :: dim, width, height, depth, mips, element_bytes, texel_block, samples, swizzle, reserved
    end type

    type, bind(c), public :: wtl_mip
        integer(c_int32_t) :: width, height, depth, pitch, rows, depth_pitch
        integer(c_int64_t) :: offset
        integer(c_int32_t) :: in_tail, tail_offset, tail_x, tail_y
    end type

    type, bind(c), public :: wtl_layout
        type(wtl_desc) :: desc
        integer(c_int32_t) :: block(3), thick, slices, first_tail_mip, mips, pattern
        integer(c_int64_t) :: slice_size, size, alignment
        type(wtl_mip) :: mip(MAX_MIPS)
    end type

    ! D3D12_PLACED_SUBRESOURCE_FOOTPRINT (32 bytes).
    type, bind(c), public :: wtl_footprint
        integer(c_int64_t) :: offset
        integer(c_int32_t) :: format, width, height, depth, row_pitch, pad
    end type

    ! A texture as the title describes it (TextureDesc): format is the DXGI
    ! number, depth_or_array the depth of 3D or the slices of others.
    type, bind(c), public :: wtl_texture_desc
        integer(c_int32_t) :: dim, width, height, depth_or_array, mips, format, samples, swizzle
    end type

    ! One data plane of a texture: offset from its start; stencil 1 for the
    ! console's separate stencil plane.
    type, bind(c), public :: wtl_plane
        integer(c_int64_t) :: offset
        integer(c_int32_t) :: stencil, reserved
        type(wtl_layout) :: layout
    end type

    type, bind(c), public :: wtl_copy
        integer(c_int32_t) :: view_subresource, target_subresource, status, reserved
    end type

    ! 256-byte micro tile dimensions by log2 element size (2D, 3D) and the
    ! 1 KiB thick block (ComputeThickBlockDimension).
    integer(i4), parameter :: B256_2D(2, 0:4) = reshape([16, 16, 16, 8, 8, 8, 8, 4, 4, 4], [2, 5])
    integer(i4), parameter :: B256_3D(3, 0:4) = reshape([8, 4, 8, 4, 4, 8, 4, 4, 4, 4, 2, 4, 2, 2, 4], [3, 5])
    integer(i4), parameter :: B1K_3D(3, 0:4) = reshape([16, 8, 8, 8, 8, 8, 8, 8, 4, 8, 4, 4, 4, 4, 4], [3, 5])
    ! addrlib GFX10_SW_256_S_RBPLUS, GFX10_SW_256_D_RBPLUS, GFX10_SW_4K_S3_RBPLUS:
    ! the coordinate bit each of the low 8 address bits takes.
    character(len=16), parameter :: MICRO(0:4, 0:2) = reshape([character(len=16) :: &
        'x0x1x2x3y0y1y2y3', '--x0x1x2y0y1y2x3', '----x0x1y0y1y2x2', '------x0y0y1x1x2', '--------y0y1x0x1', &
        'x0x1x2y1y0y2x3y3', '--x0x1x2y0y1y2x3', '----x0x1y0y1x2y2', '------x0y0x1x2y1', '--------x0y0x1y1', &
        'x0x1z0y0z1y1x2z2', '--x0z0y0z1y1x1z2', '----x0y0z0y1x1z1', '------x0z0y0x1z1', '--------z0y0x0z1'], [5, 3])

    ! Render XOR bit contributions (see the render XOR section below).
    ! Order: (bit, axis x/y, config 8/32).
    integer(i4), parameter :: RX_BITS(8, 2, 2) = reshape([ &
        4, 8, 64, 2048, 512, 9216, 16640, 32768, &
        16, 32, 128, 4096, 768, 1024, 33024, 16384, &
        4, 8, 64, 8192, 512, 2048, 5120, 33024, &
        16, 32, 128, 16384, 768, 1024, 34816, 256], [8, 2, 2])
    integer(i4), parameter :: SW_64KB_R_X = 27
contains

    ! ---- swizzle modes (addrlib ADDR_SW_* numbers) -------------------------

    pure integer(i4) function block_log2(s)
        integer(i4), intent(in) :: s
        select case (s)
        case (0); block_log2 = 0
        case (1, 2); block_log2 = 8
        case (5, 6, 21:23); block_log2 = 12
        case (9, 10, 17, 18, 24:27); block_log2 = 16
        case default; block_log2 = -1
        end select
    end function

    pure logical function standard(s)
        integer(i4), intent(in) :: s
        standard = any(s == [1, 5, 9, 17, 21, 25])
    end function

    pure logical function display(s)
        integer(i4), intent(in) :: s
        display = any(s == [2, 6, 10, 18, 22, 26])
    end function

    pure logical function pow2(v)
        integer(i4), intent(in) :: v
        pow2 = v > 0
        if (pow2) pow2 = iand(v, v - 1) == 0
    end function

    pure integer(i4) function cdiv(a, b)
        integer(i4), intent(in) :: a, b
        cdiv = (a + b - 1) / b
    end function

    pure integer(i4) function up(a, b)
        integer(i4), intent(in) :: a, b
        up = cdiv(a, b) * b
    end function

    ! Elements along one side of a mip as data sees it.
    pure integer(i4) function dim_of(texels, mip, blk)
        integer(i4), intent(in) :: texels, mip, blk
        dim_of = cdiv(max(ishft(texels, -mip), 1), blk)
    end function

    ! Elements along one side of a mip for placement (addrlib rounds up).
    pure integer(i4) function padded(texels, mip, blk)
        integer(i4), intent(in) :: texels, mip, blk
        padded = cdiv(cdiv(max(texels, 1), blk), ishft(1_i4, mip))
    end function

    ! Address bits from, from+2, ... of a tail offset as a coordinate.
    pure integer(i4) function tail_bits(offset, from)
        integer(i4), intent(in) :: offset, from
        integer(i4) :: b
        tail_bits = 0
        do b = 0, 5
            tail_bits = ior(tail_bits, ishft(ibits(offset, from + 2 * b, 1), b))
        end do
    end function

    pure logical function valid_desc(d)
        type(wtl_desc), intent(in) :: d
        valid_desc = block_log2(d%swizzle) >= 0 .and. d%dim >= 1 .and. d%dim <= 3 &
            .and. d%width >= 1 .and. d%width <= MAX_EXTENT &
            .and. d%height >= 1 .and. d%height <= MAX_EXTENT &
            .and. d%depth >= 1 .and. d%depth <= MAX_EXTENT &
            .and. d%mips >= 1 .and. d%mips <= MAX_MIPS &
            .and. pow2(d%element_bytes) .and. d%element_bytes <= 16 &
            .and. (d%texel_block == 1 .or. d%texel_block == 4) &
            .and. pow2(d%samples) .and. d%samples <= 8
        if (.not. valid_desc) return
        valid_desc = (d%samples == 1 .or. (d%dim == 2 .and. d%mips == 1 .and. d%swizzle /= 0)) &
            .and. (d%dim /= 1 .or. d%height == 1) &
            .and. (d%dim /= 3 .or. any(d%swizzle == [0, 5, 9, 17, 21, 24, 25, 26, 27]))
    end function

    ! ---- layout ------------------------------------------------------------

    integer(i4) function build(d, l) result(rc)
        type(wtl_desc), intent(in) :: d
        type(wtl_layout), intent(out) :: l
        integer(i4) :: i
        l%desc = d
        l%block = 0
        l%thick = 0
        l%slices = 0
        l%first_tail_mip = 0
        l%mips = 0
        l%pattern = PAT_NONE
        l%slice_size = 0
        l%size = 0
        l%alignment = 0
        do i = 1, MAX_MIPS
            l%mip(i) = wtl_mip(0, 0, 0, 0, 0, 0, 0_i8, 0, 0, 0, 0)
        end do
        if (.not. valid_desc(d)) then
            rc = INVALID
            return
        end if
        l%mips = d%mips
        if (block_log2(d%swizzle) == 0) then
            call linear(d, l)
        else
            call tiled(d, block_log2(d%swizzle), l)
        end if
        rc = OK
    end function

    ! HwlComputeSurfaceInfoLinear: 256-byte rows, mips smallest first, each
    ! 3D depth slice holds the chain.
    subroutine linear(d, l)
        type(wtl_desc), intent(in) :: d
        type(wtl_layout), intent(inout) :: l
        integer(i4) :: i, h, pitch, align
        integer(i8) :: offset
        logical :: three_d
        align = 256 / d%element_bytes
        three_d = d%dim == 3
        offset = 0
        do i = d%mips - 1, 0, -1
            h = padded(d%height, i, d%texel_block)
            pitch = up(padded(d%width, i, d%texel_block), align)
            l%mip(i + 1) = wtl_mip(dim_of(d%width, i, d%texel_block), dim_of(d%height, i, d%texel_block), &
                merge(dim_of(d%depth, i, 1_i4), 1_i4, three_d), pitch, h, merge(d%depth, 1_i4, three_d), &
                offset, 0, 0, 0, 0)
            offset = offset + int(pitch, i8) * h * d%element_bytes
        end do
        l%block = [align, 1_i4, 1_i4]
        l%slices = d%depth
        l%slice_size = offset
        l%size = offset * d%depth
        l%alignment = 256
        l%first_tail_mip = d%mips
        l%pattern = PAT_LINEAR
    end subroutine

    subroutine tiled(d, blog2, l)
        type(wtl_desc), intent(in) :: d
        integer(i4), intent(in) :: blog2
        type(wtl_layout), intent(inout) :: l
        integer(i4) :: elog2, amp, rest, slog2, elements, w, slices, i, max_in_tail, effective
        integer(i4) :: tail_max(3), fixed(3), blk(3), micro(2), pw, ph, pitch, rows, depth, m, toff, x, y, t
        integer(i8) :: block_bytes, slice_size, one, offset, sizes(MAX_MIPS)
        logical :: thick, three_d
        elog2 = trailz(d%element_bytes)
        block_bytes = ishft(1_i8, blog2)
        thick = d%dim == 3 .and. (standard(d%swizzle) .or. display(d%swizzle))
        three_d = d%dim == 3
        if (thick) then
            amp = (blog2 - 10) / 3
            rest = mod(blog2 - 10, 3)
            blk = [ishft(B1K_3D(1, elog2), amp), ishft(B1K_3D(2, elog2), amp + rest / 2), &
                ishft(B1K_3D(3, elog2), amp + merge(1_i4, 0_i4, rest /= 0))]
        else
            slog2 = trailz(d%samples)
            elements = blog2 - elog2 - slog2
            w = (elements + merge(1_i4, 0_i4, iand(slog2, 1_i4) == 0 .or. iand(blog2, 1_i4) /= 0)) / 2
            blk = [ishft(1_i4, w), ishft(1_i4, elements - w), 1_i4]
        end if
        slices = up(d%depth, blk(3))
        slice_size = 0
        l%first_tail_mip = d%mips
        if (d%mips == 1) then
            pitch = up(dim_of(d%width, 0_i4, d%texel_block), blk(1))
            rows = up(dim_of(d%height, 0_i4, d%texel_block), blk(2))
            l%mip(1) = wtl_mip(dim_of(d%width, 0_i4, d%texel_block), dim_of(d%height, 0_i4, d%texel_block), &
                merge(d%depth, 1_i4, three_d), pitch, rows, merge(slices, 1_i4, three_d), 0_i8, 0, 0, 0, 0)
            slice_size = int(pitch, i8) * rows * d%element_bytes * d%samples
        else
            ! GetMipTailDim
            tail_max = blk
            if (thick) then
                select case (mod(blog2, 3))
                case (0); tail_max(2) = tail_max(2) / 2
                case (1); tail_max(1) = tail_max(1) / 2
                case default; tail_max(3) = tail_max(3) / 2
                end select
            else
                tail_max(1) = tail_max(1) / 2
            end if
            ! GetMaxNumMipsInTail; 256-byte blocks have no tail.
            effective = blog2
            if (thick) effective = blog2 - (blog2 - 8) / 3
            select case (effective)
            case (8); max_in_tail = 0
            case (9:11); max_in_tail = 1 + ishft(1_i4, effective - 9)
            case default; max_in_tail = effective - 4
            end select
            ! dsMipmapHtileFix: 8- and 16-bit depth enter the tail as 32-bit.
            fixed = tail_max
            if (d%swizzle == 24 .and. elog2 <= 1) then
                fixed(1) = fixed(1) / (B256_2D(1, elog2) / B256_2D(1, 2))
                fixed(2) = fixed(2) / (B256_2D(2, elog2) / B256_2D(2, 2))
            end if
            do i = 0, d%mips - 1
                pw = padded(d%width, i, d%texel_block)
                ph = padded(d%height, i, d%texel_block)
                if (pw <= fixed(1) .and. ph <= fixed(2) .and. d%mips - i <= max_in_tail) then
                    l%first_tail_mip = i
                    slice_size = slice_size + block_bytes / blk(3)
                    exit
                end if
                pitch = up(pw, blk(1))
                rows = up(ph, blk(2))
                depth = up(merge(padded(d%depth, i, 1_i4), 1_i4, thick), blk(3))
                one = int(pitch, i8) * rows * d%element_bytes
                slice_size = slice_size + one
                sizes(i + 1) = one * blk(3)
                l%mip(i + 1) = wtl_mip(dim_of(d%width, i, d%texel_block), dim_of(d%height, i, d%texel_block), &
                    merge(dim_of(d%depth, i, 1_i4), 1_i4, three_d), pitch, rows, merge(depth, 1_i4, three_d), &
                    0_i8, 0, 0, 0, 0)
            end do
            ! Standard mips from the smallest up, after the tail block.
            offset = 0
            if (l%first_tail_mip < d%mips) offset = block_bytes
            do i = l%first_tail_mip - 1, 0, -1
                l%mip(i + 1)%offset = offset
                offset = offset + sizes(i + 1)
            end do
            if (thick) then
                micro = B256_3D(1:2, elog2)
            else
                micro = B256_2D(:, elog2)
            end if
            pitch = tail_max(1)
            rows = tail_max(2)
            do i = l%first_tail_mip, d%mips - 1
                m = max_in_tail - 1 - (i - l%first_tail_mip)
                if (m > 6) then
                    toff = ishft(16_i4, m)
                else
                    toff = ishft(m, 8)
                end if
                x = tail_bits(toff, 9_i4)
                y = tail_bits(toff, 8_i4)
                if (iand(blog2, 1_i4) /= 0) then
                    t = x
                    x = y
                    y = t
                    if (iand(elog2, 1_i4) /= 0) then
                        y = ior(ishft(y, 1), iand(x, 1_i4))
                        x = ishft(x, -1)
                    end if
                end if
                depth = 1
                if (thick) depth = up(padded(d%depth, i, 1_i4), B256_3D(3, elog2))
                l%mip(i + 1) = wtl_mip(dim_of(d%width, i, d%texel_block), dim_of(d%height, i, d%texel_block), &
                    merge(dim_of(d%depth, i, 1_i4), 1_i4, three_d), pitch, rows, depth, 0_i8, &
                    1, toff, x * micro(1), y * micro(2))
                pitch = max(pitch / 2, micro(1))
                rows = max(rows / 2, micro(2))
            end do
        end if
        ! Thick layouts store each depth slab's chain together.
        if (thick) slice_size = slice_size * blk(3)
        l%block = blk
        l%thick = merge(1_i4, 0_i4, thick)
        l%slices = slices / blk(3)
        l%slice_size = slice_size
        l%size = slice_size * l%slices
        l%alignment = block_bytes
        if (d%swizzle < 16 .and. d%samples == 1) then
            if (thick) then
                l%pattern = PAT_THICK
            else
                l%pattern = merge(PAT_D, PAT_S, display(d%swizzle))
            end if
        end if
    end subroutine

    ! For each axis, the address bit each coordinate bit lands on.
    pure subroutine axis_bits(kind, elog2, blog2, bits, n)
        integer(i4), intent(in) :: kind, elog2, blog2
        integer(i4), intent(out) :: bits(0:15, 0:2), n(0:2)
        integer(i4) :: bit, axis, index, k, order(0:2), orders
        character(len=16) :: pat
        bits = 0
        n = 0
        pat = MICRO(elog2, kind)
        do bit = 0, 7
            select case (pat(2 * bit + 1:2 * bit + 1))
            case ('x'); axis = 0
            case ('y'); axis = 1
            case ('z'); axis = 2
            case default; cycle
            end select
            index = ichar(pat(2 * bit + 2:2 * bit + 2)) - ichar('0')
            bits(index, axis) = bit
            n(axis) = max(n(axis), index + 1)
        end do
        order = [1, 0, 2]
        orders = merge(3_i4, 2_i4, kind == PAT_THICK)
        k = 0
        do bit = 8, blog2 - 1
            axis = order(mod(k, orders))
            bits(n(axis), axis) = bit
            n(axis) = n(axis) + 1
            k = k + 1
        end do
    end subroutine

    pure integer(i8) function deposit(bits, n, c)
        integer(i4), intent(in) :: bits(0:15), n, c
        integer(i4) :: i
        deposit = 0
        do i = 0, n - 1
            if (btest(c, i)) deposit = ior(deposit, ishft(1_i8, bits(i)))
        end do
    end function

    ! Byte offset of element (x, y) of mip `mip` in array or depth slice z.
    integer(i4) function element_offset(l, mip, x, y, z, at) result(rc)
        type(wtl_layout), intent(in) :: l
        integer(i4), intent(in) :: mip, x, y, z
        integer(i8), intent(out) :: at
        integer(i4) :: depth, bits(0:15, 0:2), n(0:2)
        at = 0
        bits = 0
        n = 0
        if (l%mips < 1 .or. mip < 0 .or. mip >= l%mips) then
            rc = INVALID
            return
        end if
        associate (m => l%mip(mip + 1))
            depth = l%slices
            if (l%desc%dim == 3) depth = m%depth
            if (x < 0 .or. y < 0 .or. z < 0 .or. x >= m%width .or. y >= m%height .or. z >= depth) then
                rc = INVALID
                return
            end if
            if (l%pattern == PAT_NONE) then
                rc = UNSUPPORTED
                return
            end if
        end associate
        if (l%pattern /= PAT_LINEAR) call axis_bits(l%pattern, trailz(l%desc%element_bytes), trailz(l%alignment), bits, n)
        at = address(l, bits, n, mip, x, y, z)
        rc = OK
    end function

    ! The address of an element known to lie inside an addressable layout;
    ! `bits` and `n` from axis_bits for its pattern (unused when linear).
    pure integer(i8) function address(l, bits, n, mip, x, y, z)
        type(wtl_layout), intent(in) :: l
        integer(i4), intent(in) :: bits(0:15, 0:2), n(0:2), mip, x, y, z
        integer(i4) :: slice, zz, xx, yy, lg
        integer(i8) :: base
        associate (m => l%mip(mip + 1))
            slice = z
            zz = 0
            if (l%thick /= 0) then
                slice = z / l%block(3)
                zz = mod(z, l%block(3))
            end if
            base = slice * l%slice_size + m%offset
            if (l%pattern == PAT_LINEAR) then
                address = base + (int(y, i8) * m%pitch + x) * l%desc%element_bytes
            else
                lg = trailz(l%alignment)
                yy = y + m%tail_y
                xx = x + m%tail_x
                address = base + ishft(int(yy / l%block(2), i8) * (m%pitch / l%block(1)), lg) &
                    + ior(deposit(bits(:, 1), n(1), mod(yy, l%block(2))), deposit(bits(:, 2), n(2), zz)) &
                    + ishft(int(xx / l%block(1), i8), lg) + deposit(bits(:, 0), n(0), mod(xx, l%block(1)))
            end if
        end associate
    end function

    ! Whether two thin subresources of addressable layouts read the same
    ! guest bytes element for element (different modes can coincide on
    ! small regions). Bounded: larger mips are not compared (false).
    logical function same_elements(t, tb, tn, t_start, tm, ts, v, vb, vn, v_start, vm, vs)
        type(wtl_layout), intent(in) :: t, v
        integer(i4), intent(in) :: tb(0:15, 0:2), tn(0:2), vb(0:15, 0:2), vn(0:2), tm, ts, vm, vs
        integer(i8), intent(in) :: t_start, v_start
        integer(i4), parameter :: MAX_COMPARED = 65536
        integer(i4) :: x, y
        same_elements = .false.
        if (t%pattern == PAT_NONE .or. v%pattern == PAT_NONE .or. t%desc%dim /= v%desc%dim &
            .or. t%desc%element_bytes /= v%desc%element_bytes .or. t%desc%texel_block /= v%desc%texel_block) return
        associate (a => t%mip(tm + 1), b => v%mip(vm + 1))
            if (a%width /= b%width .or. a%height /= b%height) return
            if (int(b%width, i8) * b%height > MAX_COMPARED) return
            do y = 0, b%height - 1
                do x = 0, b%width - 1
                    if (t_start + address(t, tb, tn, tm, x, y, ts) /= v_start + address(v, vb, vn, vm, x, y, vs)) return
                end do
            end do
        end associate
        same_elements = .true.
    end function

    ! Bytes from the texture's start that mip `first` and the smaller ones take.
    pure integer(i8) function bytes_from(l, first)
        type(wtl_layout), intent(in) :: l
        integer(i4), intent(in) :: first
        integer(i4) :: i
        integer(i8) :: need
        bytes_from = l%size
        if (first <= 0 .or. l%slices /= 1 .or. l%thick /= 0 .or. l%desc%dim == 3 &
            .or. l%desc%samples /= 1 .or. first >= l%desc%mips) return
        need = 0
        do i = first + 1, l%mips
            if (l%mip(i)%in_tail /= 0) then
                need = max(need, l%alignment)
            else
                need = max(need, l%mip(i)%offset + int(l%mip(i)%pitch, i8) * l%mip(i)%rows * l%desc%element_bytes)
            end if
        end do
        bytes_from = min(need, l%size)
    end function

    ! Bytes one subresource occupies from its first block (a tail mip: the
    ! whole tail block it shares).
    pure integer(i8) function mip_bytes(l, mip)
        type(wtl_layout), intent(in) :: l
        integer(i4), intent(in) :: mip
        associate (m => l%mip(mip + 1))
            if (m%in_tail /= 0) then
                mip_bytes = l%alignment
            else
                mip_bytes = int(m%pitch, i8) * m%rows * l%desc%element_bytes * l%desc%samples
                if (l%thick /= 0) mip_bytes = mip_bytes * l%block(3)
            end if
        end associate
    end function

    ! Byte range of subresource (mip, slice) from the texture's start. A 3D
    ! mip (slice 0) is bounded from its first slab to the end of its last.
    integer(i4) function footprint(l, mip, slice, start, bytes) result(rc)
        type(wtl_layout), intent(in) :: l
        integer(i4), intent(in) :: mip, slice
        integer(i8), intent(out) :: start, bytes
        integer(i4) :: last
        start = 0
        bytes = 0
        rc = INVALID
        if (l%mips < 1 .or. mip < 0 .or. mip >= l%mips) return
        associate (m => l%mip(mip + 1))
            if (l%desc%dim == 3) then
                if (slice /= 0) return
                last = m%depth - 1
                if (l%thick /= 0) last = last / l%block(3)
                start = m%offset
                bytes = last * l%slice_size + mip_bytes(l, mip)
            else
                if (slice < 0 .or. slice >= l%slices) return
                start = slice * l%slice_size + m%offset
                bytes = mip_bytes(l, mip)
            end if
        end associate
        rc = OK
    end function

    pure logical function same_kind(a, b)
        type(wtl_layout), intent(in) :: a, b
        same_kind = a%desc%dim == b%desc%dim .and. a%desc%element_bytes == b%desc%element_bytes &
            .and. a%desc%texel_block == b%desc%texel_block .and. a%desc%samples == b%desc%samples &
            .and. a%desc%swizzle == b%desc%swizzle .and. all(a%block == b%block) .and. a%thick == b%thick
    end function

    pure logical function same_mip(a, b)
        type(wtl_mip), intent(in) :: a, b
        ! Padding rows only size the footprint: element addresses depend on
        ! the pitch, the block and the tail position.
        same_mip = a%width == b%width .and. a%height == b%height .and. a%depth == b%depth &
            .and. a%pitch == b%pitch &
            .and. a%in_tail == b%in_tail .and. a%tail_offset == b%tail_offset &
            .and. a%tail_x == b%tail_x .and. a%tail_y == b%tail_y
    end function

    ! For every view subresource (D3D12 order, mip + slice * mips; 3D: mip),
    ! the target subresource whose guest bytes it reads element for element
    ! (MATCHED), or that it lies outside the target (OUTSIDE), overlaps it
    ! without an exact match (CONFLICT: no bit-preserving copy exists), or
    ! is a case not matched here (SUB_UNSUPPORTED: 3D partial views).
    integer(i4) function plan(t, t_start, v, v_start, out, cap, count) result(rc)
        type(wtl_layout), intent(in) :: t, v
        integer(i8), intent(in) :: t_start, v_start
        integer(i4), intent(in) :: cap
        type(wtl_copy), intent(inout) :: out(*)
        integer(i4), intent(out) :: count
        integer(i4) :: vm, vs, tm, ts, s0, s1, k, n_slices, n_matched, st, sub, frc
        integer(i8) :: a, an, b, bn
        integer(i4) :: tb(0:15, 0:2), tn(0:2), vb(0:15, 0:2), vn(0:2)
        logical :: alike, exact, three_d
        rc = INVALID
        count = 0
        if (t%mips < 1 .or. v%mips < 1) return
        three_d = t%desc%dim == 3 .or. v%desc%dim == 3
        n_slices = v%slices
        if (three_d) n_slices = 1
        count = v%mips * n_slices
        if (count > cap) then
            rc = CAPACITY
            return
        end if
        alike = same_kind(t, v)
        tb = 0
        tn = 0
        vb = 0
        vn = 0
        if (t%pattern >= 0 .and. t%pattern /= PAT_LINEAR) &
            call axis_bits(t%pattern, trailz(t%desc%element_bytes), trailz(t%alignment), tb, tn)
        if (v%pattern >= 0 .and. v%pattern /= PAT_LINEAR) &
            call axis_bits(v%pattern, trailz(v%desc%element_bytes), trailz(v%alignment), vb, vn)
        n_matched = 0
        do vs = 0, n_slices - 1
            do vm = 0, v%mips - 1
                k = vm + vs * v%mips + 1
                frc = footprint(v, vm, vs, a, an)
                a = a + v_start
                st = OUTSIDE
                sub = -1
                if (frc == OK .and. a < t_start + t%size .and. a + an > t_start) then
                    if (three_d) then
                        st = SUB_UNSUPPORTED
                        if (alike .and. t_start == v_start .and. t%desc%width == v%desc%width &
                            .and. t%desc%height == v%desc%height .and. t%desc%depth == v%desc%depth &
                            .and. t%mips == v%mips) then
                            st = MATCHED
                            sub = vm
                        end if
                    else
                        s0 = int(max(a - t_start, 0_i8) / t%slice_size, i4)
                        s1 = int(min((a + an - 1 - t_start) / t%slice_size, int(t%slices - 1, i8)), i4)
                        search: do ts = s0, s1
                            do tm = 0, t%mips - 1
                                frc = footprint(t, tm, ts, b, bn)
                                b = b + t_start
                                if (frc /= OK .or. b >= a + an .or. b + bn <= a) cycle
                                exact = alike .and. b == a .and. same_mip(t%mip(tm + 1), v%mip(vm + 1))
                                ! Pipe/bank XOR and MSAA: only the same slice of
                                ! a texture at the same address.
                                if (exact .and. t%pattern == PAT_NONE) exact = t_start == v_start .and. ts == vs
                                if (.not. exact) exact = same_elements(t, tb, tn, t_start, tm, ts, v, vb, vn, v_start, vm, vs)
                                if (exact) then
                                    st = MATCHED
                                    sub = tm + ts * t%mips
                                    exit search
                                end if
                                if (st == OUTSIDE) then
                                    st = CONFLICT
                                    sub = tm + ts * t%mips
                                end if
                            end do
                        end do search
                    end if
                end if
                if (st == MATCHED) n_matched = n_matched + 1
                out(k)%view_subresource = k - 1
                out(k)%target_subresource = sub
                out(k)%status = st
                out(k)%reserved = 0
            end do
        end do
        rc = n_matched
    end function

    ! TEXTURE.NUKE P0.2: copies subresource (mip, slice) out of tiled memory
    ! (`src`, the texture from its start: at least bytes_from(mip) bytes) into
    ! linear rows `row_pitch` bytes apart and depth slices (3D, slice 0)
    ! `depth_pitch` apart, as wombatvi_formats Layout::detile. An element's
    ! address is its row's (x 0) plus a column offset common to every row,
    ! so a row's contiguous runs are found once and repeat on every row.
    ! Every run is bounds-checked. INVALID: bad mip/slice; UNSUPPORTED: no
    ! addressing pattern (XOR, MSAA) or a block wider than MAX_BLOCK_X;
    ! CAPACITY: a buffer or pitch too small (Rust Error::TooSmall).
    ! TEXTURE.NUKE P0.3: every refusal of `detile` made before it writes,
    ! with no buffers: production checks each subresource with this before
    ! writing any, so a refused generation leaves the staging buffer whole.
    ! `detile` runs this first, so the two cannot drift.
    integer(i4) function detile_check(l, mip, slice, src_len, dst_len, row_pitch, depth_pitch) result(rc)
        type(wtl_layout), intent(in) :: l
        integer(i4), intent(in) :: mip, slice
        integer(i8), intent(in) :: src_len, dst_len, row_pitch, depth_pitch
        integer(i4), parameter :: MAX_BLOCK_X = 1024
        integer(i8), parameter :: LIMIT = ishft(1_i8, 40)
        integer(i4) :: first, bw
        integer(i8) :: bytes, slice_bytes, need
        rc = INVALID
        if (src_len < 0 .or. dst_len < 0) return
        if (l%mips < 1 .or. mip < 0 .or. mip >= l%mips) return
        first = slice
        if (l%desc%dim == 3) then
            if (slice /= 0) return
            first = 0
        end if
        if (first < 0 .or. first >= l%slices) return
        rc = UNSUPPORTED
        if (l%pattern == PAT_NONE) return
        if (l%pattern /= PAT_LINEAR) then
            bw = l%block(1)
            if (bw < 1 .or. bw > MAX_BLOCK_X .or. popcnt(bw) /= 1) return
        end if
        associate (m => l%mip(mip + 1))
            bytes = int(m%width, i8) * l%desc%element_bytes
            rc = CAPACITY
            if (row_pitch < bytes .or. row_pitch > LIMIT .or. depth_pitch < 0 .or. depth_pitch > LIMIT) return
            slice_bytes = int(m%height - 1, i8) * row_pitch + bytes
            if (m%depth > 1 .and. depth_pitch < slice_bytes) return
            need = int(m%depth - 1, i8) * depth_pitch + slice_bytes
            if (src_len < bytes_from(l, mip) .or. dst_len < need) return
        end associate
        rc = OK
    end function

    integer(i4) function detile(l, mip, slice, src, src_len, dst, dst_len, row_pitch, depth_pitch) result(rc)
        type(wtl_layout), intent(in) :: l
        integer(i4), intent(in) :: mip, slice
        integer(i8), intent(in) :: src_len, dst_len, row_pitch, depth_pitch
        integer(c_int8_t), intent(in) :: src(src_len)
        integer(c_int8_t), intent(inout) :: dst(dst_len)
        integer(i4), parameter :: MAX_BLOCK_X = 1024, MAX_RUNS = 2048
        integer(i8), parameter :: LIMIT = ishft(1_i8, 40)
        integer(i4) :: bits(0:15, 0:2), n(0:2), first, depth, z, y, x, ne, bw, bwlog, lg, tx, xx, runs, r
        integer(i8) :: bytes, slice_bytes, need, row, lin, t, at, len, col0, prev, lo, hi
        integer(i4) :: uniform, body
        integer(i8) :: dep(0:MAX_BLOCK_X - 1), run_at(MAX_RUNS), run_from(MAX_RUNS), run_len(MAX_RUNS)
        logical :: linear, cached
        rc = INVALID
        bw = 1
        bwlog = 0
        lg = 0
        tx = 0
        col0 = 0
        lo = 0
        hi = 0
        uniform = 0
        body = 0
        rc = detile_check(l, mip, slice, src_len, dst_len, row_pitch, depth_pitch)
        if (rc /= OK) return
        rc = INVALID
        if (l%mips < 1 .or. mip < 0 .or. mip >= l%mips) return
        first = slice
        if (l%desc%dim == 3) then
            if (slice /= 0) return
            first = 0
        end if
        if (first < 0 .or. first >= l%slices) return
        if (l%pattern == PAT_NONE) then
            rc = UNSUPPORTED
            return
        end if
        linear = l%pattern == PAT_LINEAR
        associate (m => l%mip(mip + 1))
            ne = l%desc%element_bytes
            depth = m%depth
            bytes = int(m%width, i8) * ne
            rc = CAPACITY
            if (row_pitch < bytes .or. row_pitch > LIMIT .or. depth_pitch < 0 .or. depth_pitch > LIMIT) return
            slice_bytes = int(m%height - 1, i8) * row_pitch + bytes
            if (depth > 1 .and. depth_pitch < slice_bytes) return
            need = int(depth - 1, i8) * depth_pitch + slice_bytes
            if (src_len < bytes_from(l, mip) .or. dst_len < need) return
            bits = 0
            n = 0
            runs = 0
            cached = .false.
            if (.not. linear) then
                call axis_bits(l%pattern, trailz(l%desc%element_bytes), trailz(l%alignment), bits, n)
                bw = l%block(1)
                if (bw < 1 .or. bw > MAX_BLOCK_X .or. popcnt(bw) /= 1) then
                    rc = UNSUPPORTED
                    return
                end if
                bwlog = trailz(bw)
                lg = trailz(l%alignment)
                do x = 0, bw - 1
                    dep(x) = deposit(bits(:, 0), n(0), x)
                end do
                tx = m%tail_x
                col0 = ishft(int(ishft(tx, -bwlog), i8), lg) + dep(iand(tx, bw - 1))
                ! The runs of a row, relative to its x 0 address.
                cached = .true.
                prev = -1
                do x = 0, m%width - 1
                    xx = x + tx
                    at = ishft(int(ishft(xx, -bwlog), i8), lg) + dep(iand(xx, bw - 1)) - col0
                    if (runs > 0 .and. at == prev) then
                        run_len(runs) = run_len(runs) + ne
                    else
                        if (runs == MAX_RUNS) then
                            cached = .false.
                            exit
                        end if
                        runs = runs + 1
                        run_at(runs) = at
                        run_from(runs) = int(x, i8) * ne
                        run_len(runs) = ne
                    end if
                    prev = at + ne
                end do
                if (cached) then
                    lo = minval(run_at(1:runs))
                    hi = maxval(run_at(1:runs) + run_len(1:runs))
                    ! Every run but the last of one length in 4..64: those
                    ! take the literal-length copies.
                    uniform = 0
                    body = 0
                    if (runs > 1) then
                        len = run_len(1)
                        if (all(run_len(1:runs - 1) == len) .and. (len == 4 .or. len == 8 .or. len == 16 &
                            .or. len == 32 .or. len == 64)) then
                            uniform = int(len, i4)
                            body = runs - 1
                        end if
                    end if
                end if
            end if
            do z = 0, depth - 1
                do y = 0, m%height - 1
                    lin = int(z, i8) * depth_pitch + int(y, i8) * row_pitch
                    row = address(l, bits, n, mip, 0, y, first + z)
                    if (linear) then
                        if (row < 0 .or. row + bytes > src_len) return
                        dst(lin + 1:lin + bytes) = src(row + 1:row + bytes)
                    else if (cached) then
                        ! One bounds check per row; uniform runs are copied
                        ! with a literal length (inlined moves, no memcpy call).
                        if (row + lo < 0 .or. row + hi > src_len) return
                        select case (uniform)
                        case (4)
                            do r = 1, body
                                t = row + run_at(r)
                                at = lin + run_from(r)
                                dst(at + 1:at + 4) = src(t + 1:t + 4)
                            end do
                        case (8)
                            do r = 1, body
                                t = row + run_at(r)
                                at = lin + run_from(r)
                                dst(at + 1:at + 8) = src(t + 1:t + 8)
                            end do
                        case (16)
                            do r = 1, body
                                t = row + run_at(r)
                                at = lin + run_from(r)
                                dst(at + 1:at + 16) = src(t + 1:t + 16)
                            end do
                        case (32)
                            do r = 1, body
                                t = row + run_at(r)
                                at = lin + run_from(r)
                                dst(at + 1:at + 32) = src(t + 1:t + 32)
                            end do
                        case (64)
                            do r = 1, body
                                t = row + run_at(r)
                                at = lin + run_from(r)
                                dst(at + 1:at + 64) = src(t + 1:t + 64)
                            end do
                        end select
                        do r = body + 1, runs
                            t = row + run_at(r)
                            len = run_len(r)
                            dst(lin + run_from(r) + 1:lin + run_from(r) + len) = src(t + 1:t + len)
                        end do
                    else
                        ! More runs than the table holds: one element at a time.
                        do x = 0, m%width - 1
                            xx = x + tx
                            t = row + ishft(int(ishft(xx, -bwlog), i8), lg) + dep(iand(xx, bw - 1)) - col0
                            if (t < 0 .or. t + ne > src_len) return
                            dst(lin + int(x, i8) * ne + 1:lin + int(x + 1, i8) * ne) = src(t + 1:t + ne)
                        end do
                    end if
                end do
            end do
        end associate
        rc = OK
    end function

    ! TEXTURE.NUKE P0.8: the inverse of `detile` (Rust `Layout::tile`):
    ! linear `src` (rows `row_pitch`, depth slices `depth_pitch` apart) into
    ! the tiled `dst`, element for element where `detile` reads. Same
    ! refusals, checked by `detile_check` with the roles of the buffers
    ! swapped, before anything is written; bytes of `dst` the subresource
    ! does not cover are left as they were.
    integer(i4) function tile(l, mip, slice, src, src_len, dst, dst_len, row_pitch, depth_pitch) result(rc)
        type(wtl_layout), intent(in) :: l
        integer(i4), intent(in) :: mip, slice
        integer(i8), intent(in) :: src_len, dst_len, row_pitch, depth_pitch
        integer(c_int8_t), intent(in) :: src(src_len)
        integer(c_int8_t), intent(inout) :: dst(dst_len)
        integer(i4), parameter :: MAX_RUNS = 2048
        integer(i4) :: bits(0:15, 0:2), n(0:2), first, z, y, x, ne, bw, bwlog, lg, tx, xx, runs, r
        integer(i8) :: bytes, row, lin, t, at, col0, prev, lo, hi, len
        integer(i8) :: dep(0:1023), run_at(MAX_RUNS), run_from(MAX_RUNS), run_len(MAX_RUNS)
        logical :: linear, cached
        rc = detile_check(l, mip, slice, dst_len, src_len, row_pitch, depth_pitch)
        if (rc /= OK) return
        first = slice
        if (l%desc%dim == 3) first = 0
        linear = l%pattern == PAT_LINEAR
        bits = 0
        n = 0
        bw = 1
        bwlog = 0
        lg = 0
        tx = 0
        col0 = 0
        lo = 0
        hi = 0
        runs = 0
        cached = .false.
        associate (m => l%mip(mip + 1))
            ne = l%desc%element_bytes
            bytes = int(m%width, i8) * ne
            if (.not. linear) then
                call axis_bits(l%pattern, trailz(l%desc%element_bytes), trailz(l%alignment), bits, n)
                bw = l%block(1)
                bwlog = trailz(bw)
                lg = trailz(l%alignment)
                do x = 0, bw - 1
                    dep(x) = deposit(bits(:, 0), n(0), x)
                end do
                tx = m%tail_x
                col0 = ishft(int(ishft(tx, -bwlog), i8), lg) + dep(iand(tx, bw - 1))
                cached = .true.
                prev = -1
                do x = 0, m%width - 1
                    xx = x + tx
                    at = ishft(int(ishft(xx, -bwlog), i8), lg) + dep(iand(xx, bw - 1)) - col0
                    if (runs > 0 .and. at == prev) then
                        run_len(runs) = run_len(runs) + ne
                    else
                        if (runs == MAX_RUNS) then
                            cached = .false.
                            exit
                        end if
                        runs = runs + 1
                        run_at(runs) = at
                        run_from(runs) = int(x, i8) * ne
                        run_len(runs) = ne
                    end if
                    prev = at + ne
                end do
                if (cached) then
                    lo = minval(run_at(1:runs))
                    hi = maxval(run_at(1:runs) + run_len(1:runs))
                end if
            end if
            rc = CAPACITY
            do z = 0, m%depth - 1
                do y = 0, m%height - 1
                    lin = int(z, i8) * depth_pitch + int(y, i8) * row_pitch
                    row = address(l, bits, n, mip, 0, y, first + z)
                    if (linear) then
                        if (row < 0 .or. row + bytes > dst_len) return
                        dst(row + 1:row + bytes) = src(lin + 1:lin + bytes)
                    else if (cached) then
                        if (row + lo < 0 .or. row + hi > dst_len) return
                        do r = 1, runs
                            t = row + run_at(r)
                            len = run_len(r)
                            dst(t + 1:t + len) = src(lin + run_from(r) + 1:lin + run_from(r) + len)
                        end do
                    else
                        do x = 0, m%width - 1
                            xx = x + tx
                            t = row + ishft(int(ishft(xx, -bwlog), i8), lg) + dep(iand(xx, bw - 1)) - col0
                            if (t < 0 .or. t + ne > dst_len) return
                            dst(t + 1:t + ne) = src(lin + int(x, i8) * ne + 1:lin + int(x + 1, i8) * ne)
                        end do
                    end if
                end do
            end do
        end associate
        rc = OK
    end function

    ! TEXTURE.NUKE P0.8: the row and run lists the hybrid detile executor
    ! (crates/experimental-memory/native/preload.cpp, fox_detile_create_v1)
    ! takes, as Rust `Layout::detile_plan` makes them: rows(y+1) the tiled
    ! offset of row y's column 0 contribution excluded (base + row part),
    ! runs(:, r) = [tiled offset from the row's base, bytes], merged while
    ! the tiled bytes stay contiguous (linear: one run of the row). Refused
    ! (UNSUPPORTED) where Rust `detile_geometry` refuses: no addressing
    ! (XOR, MSAA), 3D, a mip deeper than 1, slice outside, extents above
    ! 16384; INVALID for a mip outside; CAPACITY when the caller's arrays
    ! are short (rows: height, runs: width suffice). Writes nothing else;
    ! no allocation.
    integer(i4) function detile_plan(l, mip, slice, rows, rows_cap, runs, runs_cap, n_rows, n_runs) result(rc)
        type(wtl_layout), intent(in) :: l
        integer(i4), intent(in) :: mip, slice, rows_cap, runs_cap
        integer(i8), intent(inout) :: rows(*), runs(2, *)
        integer(i4), intent(out) :: n_rows, n_runs
        integer(i4) :: bits(0:15, 0:2), n(0:2), x, y, xx, yy, bw, bwlog, bh, bhlog, lg, tx, ne
        integer(i8) :: col0, at, prev, base, per
        integer(i8) :: dep(0:1023), depy(0:1023)
        n_rows = 0
        lg = 0
        n_runs = 0
        rc = INVALID
        if (l%mips < 1 .or. mip < 0 .or. mip >= l%mips .or. slice < 0) return
        rc = UNSUPPORTED
        if (l%pattern == PAT_NONE .or. l%desc%dim == 3 .or. slice >= l%slices) return
        associate (m => l%mip(mip + 1))
            if (m%depth /= 1 .or. m%width > MAX_EXTENT .or. m%height > MAX_EXTENT) return
            ! Offsets must stay far from the 64-bit limit: the row/run sums
            ! below add at most extent * pitch * 2**16 to the slice base.
            if (l%slice_size < 0 .or. m%offset < 0 .or. m%offset > ishft(1_i8, 62)) return
            if (slice > 0) then
                if (l%slice_size > (ishft(1_i8, 62) - m%offset) / slice) return
            end if
            ne = l%desc%element_bytes
            ! A layout handed in over the ABI is not trusted to come from the
            ! engine: element sizes and alignments index the bit tables.
            if (ne < 1 .or. ne > 16 .or. popcnt(ne) /= 1) return
            if (l%pattern /= PAT_LINEAR) then
                if (l%pattern < PAT_S .or. l%pattern > PAT_THICK) return
                if (popcnt(l%alignment) /= 1 .or. l%alignment < 256_i8 .or. l%alignment > 65536_i8) return
            end if
            if (m%width < 0 .or. m%height < 0 .or. m%pitch < 0 .or. m%tail_x < 0 .or. m%tail_y < 0) return
            if (m%tail_x > MAX_EXTENT .or. m%tail_y > MAX_EXTENT .or. m%pitch > 4 * MAX_EXTENT) return
            rc = CAPACITY
            if (rows_cap < m%height .or. runs_cap < 1) return
            bits = 0
            n = 0
            col0 = 0
            if (l%pattern == PAT_LINEAR) then
                runs(1, 1) = 0
                runs(2, 1) = int(m%width, i8) * ne
                n_runs = 1
            else
                call axis_bits(l%pattern, trailz(ne), trailz(l%alignment), bits, n)
                bw = l%block(1)
                rc = UNSUPPORTED
                if (bw < 1 .or. bw > 1024 .or. popcnt(bw) /= 1) return
                rc = CAPACITY
                bwlog = trailz(bw)
                lg = trailz(l%alignment)
                do x = 0, bw - 1
                    dep(x) = deposit(bits(:, 0), n(0), x)
                end do
                tx = m%tail_x
                col0 = ishft(int(ishft(tx, -bwlog), i8), lg) + dep(iand(tx, bw - 1))
                prev = -1
                do x = 0, m%width - 1
                    xx = x + tx
                    at = ishft(int(ishft(xx, -bwlog), i8), lg) + dep(iand(xx, bw - 1))
                    if (n_runs > 0 .and. at == prev) then
                        runs(2, n_runs) = runs(2, n_runs) + ne
                    else
                        if (n_runs == runs_cap) then
                            n_runs = 0
                            return
                        end if
                        n_runs = n_runs + 1
                        runs(1, n_runs) = at
                        runs(2, n_runs) = ne
                    end if
                    prev = at + ne
                end do
            end if
            ! Row bases without the column part: as `address(0, y) - col0`,
            ! with the row pattern looked up per block row (2D: no depth bits).
            base = int(slice, i8) * l%slice_size + m%offset
            if (l%pattern == PAT_LINEAR) then
                do y = 0, m%height - 1
                    rows(y + 1) = base + int(y, i8) * m%pitch * ne
                end do
            else
                bh = l%block(2)
                rc = UNSUPPORTED
                if (bh < 1 .or. bh > 1024 .or. popcnt(bh) /= 1) return
                do y = 0, bh - 1
                    depy(y) = deposit(bits(:, 1), n(1), y)
                end do
                bhlog = trailz(bh)
                per = ishft(int(m%pitch / l%block(1), i8), lg)
                do y = 0, m%height - 1
                    yy = y + m%tail_y
                    rows(y + 1) = base + int(ishft(yy, -bhlog), i8) * per + depy(iand(yy, bh - 1))
                end do
            end if
            n_rows = m%height
        end associate
        rc = OK
    end function

    ! ---- render XOR (one layout) -------------------------------------------
    ! TEXTURE.NUKE P0.8, from Rust `RenderPipeConfig` (crates/wombatvi-formats
    ! texture.rs): AMD addrlib gfx10SwizzlePattern.h,
    ! GFX10_SW_64K_R_X_1xaa_RBPLUS_PATINFO, 4 bytes/element; the contributions
    ! of X0..X7 and Y0..Y7 to the low 16 address bits, for the console's two
    ! pipe/packer rows (8 pipes 4 packers: Series S; 32 pipes 8 packers:
    ! Series X). XCL matched every texel against the console's own library.
    ! The pipe configuration index (1: 8 pipes, 2: 32 pipes) when `l` is the
    ! one XOR layout addressed (Rust `configure_render_xor`): one 256x256 R32
    ! plane, 2D, single-sampled, one mip, 128x128 blocks, 256 KiB; else 0.
    pure integer(i4) function rx_config(l, pipes)
        type(wtl_layout), intent(in) :: l
        integer(i4), intent(in) :: pipes
        rx_config = 0
        if (pipes /= 8 .and. pipes /= 32) return
        if (l%desc%dim /= 2 .or. l%desc%swizzle /= SW_64KB_R_X) return
        if (l%desc%width /= 256 .or. l%desc%height /= 256 .or. l%desc%depth /= 1 .or. l%desc%mips /= 1) return
        if (l%desc%element_bytes /= 4 .or. l%desc%texel_block /= 1 .or. l%desc%samples /= 1) return
        if (any(l%block /= [128, 128, 1]) .or. l%size /= 262144_i8) return
        rx_config = merge(1, 2, pipes == 8)
    end function

    pure integer(i8) function rx_offset(k, x, y)
        integer(i4), intent(in) :: k, x, y
        integer(i4) :: b, a
        a = 0
        do b = 0, 7
            if (btest(x, b)) a = ieor(a, RX_BITS(b + 1, 1, k))
            if (btest(y, b)) a = ieor(a, RX_BITS(b + 1, 2, k))
        end do
        rx_offset = int((y / 128) * 2 + x / 128, i8) * 65536_i8 + a
    end function

    ! The checks of `detile` for the render XOR layout (it is addressable):
    ! as `detile_check`, its addressing pattern taken as present.
    integer(i4) function rx_check(l, pipes, mip, slice, tiled_len, linear_len, row_pitch, k) result(rc)
        type(wtl_layout), intent(in) :: l
        integer(i4), intent(in) :: pipes, mip, slice
        integer(i8), intent(in) :: tiled_len, linear_len, row_pitch
        integer(i4), intent(out) :: k
        type(wtl_layout) :: c
        k = rx_config(l, pipes)
        rc = UNSUPPORTED
        if (k == 0) return
        c = l
        c%pattern = PAT_LINEAR
        rc = detile_check(c, mip, slice, tiled_len, linear_len, row_pitch, 0_i8)
    end function

    ! Copies the render XOR layout in one direction (`to_tiled`), 16-byte
    ! runs: X0 and X1 select adjacent dwords in both configurations.
    integer(i4) function rx_copy(l, pipes, mip, slice, tiled, tiled_len, lin, lin_len, row_pitch, to_tiled) result(rc)
        type(wtl_layout), intent(in) :: l
        integer(i4), intent(in) :: pipes, mip, slice
        integer(i8), intent(in) :: tiled_len, lin_len, row_pitch
        integer(c_int8_t), intent(inout) :: tiled(tiled_len), lin(lin_len)
        logical, intent(in) :: to_tiled
        integer(i4) :: k, x, y
        integer(i8) :: t, a
        rc = rx_check(l, pipes, mip, slice, tiled_len, lin_len, row_pitch, k)
        if (rc /= OK) return
        do y = 0, 255
            do x = 0, 255, 4
                t = rx_offset(k, x, y)
                a = int(y, i8) * row_pitch + 4_i8 * x
                if (to_tiled) then
                    tiled(t + 1:t + 16) = lin(a + 1:a + 16)
                else
                    lin(a + 1:a + 16) = tiled(t + 1:t + 16)
                end if
            end do
        end do
    end function

    ! TEXTURE.NUKE P0.3: whether the host upload footprints (D3D12
    ! GetCopyableFootprints: `fp`, `rows`, `total`) can hold the guest
    ! subresources they receive. Subresource i is guest mip first + mod(i,
    ! mips), slice i / mips (3D: depth slices in the footprint). status(i):
    ! 0 fits; 1 guest row bytes exceed RowPitch; 2 rows differ; 3 depth
    ! differs; 4 width in elements differs; 5 Offset not a multiple of 512 or
    ! RowPitch of 256; 6 outside `total` or into the next subresource;
    ! 7 mip or slice outside the guest layout; 8 the host format's elements are
    ! not the guest's (a stand-in format). Returns how many do not fit,
    ! or INVALID for bad arguments.
    integer(i4) function upload_check(l, first, mips, count, fp, rows, total, status) result(rc)
        type(wtl_layout), intent(in) :: l
        integer(i4), intent(in) :: first, mips, count
        type(wtl_footprint), intent(in) :: fp(count)
        integer(i4), intent(in) :: rows(count)
        integer(i8), intent(in) :: total
        integer(i4), intent(out) :: status(count)
        integer(i4) :: i, mip, slice, depth, blk, ne, host(4)
        integer(i8) :: row_bytes, pitch, need, limit
        rc = INVALID
        if (count < 0 .or. mips < 1 .or. first < 0 .or. total < 0 .or. l%mips < 1) return
        rc = 0
        blk = max(1, l%desc%texel_block)
        ne = l%desc%element_bytes
        do i = 1, count
            status(i) = 0
            mip = first + mod(i - 1, mips)
            slice = (i - 1) / mips
            if (mip >= l%mips .or. (l%desc%dim == 3 .and. slice /= 0) .or. (l%desc%dim /= 3 .and. slice >= l%slices)) then
                status(i) = 7
            else
                associate (m => l%mip(mip + 1), f => fp(i))
                    depth = 1
                    if (l%desc%dim == 3) depth = m%depth
                    pitch = int(f%row_pitch, i8)
                    if (pitch < 0) pitch = pitch + ishft(1_i8, 32)
                    row_bytes = int(m%width, i8) * ne
                    need = int(depth - 1, i8) * pitch * rows(i) + int(m%height - 1, i8) * pitch + row_bytes
                    limit = total
                    if (i < count) limit = min(total, fp(i + 1)%offset)
                    host = 0
                    if (wtf_format_c(f%format, host) /= 0) host = 0
                    if (host(1) /= 0 .and. (host(1) /= ne .or. host(2) /= blk)) then
                        ! The host texture's elements are not the guest's
                        ! (a stand-in format): raw guest bytes do not fit it.
                        status(i) = 8
                    else if (row_bytes > pitch) then
                        status(i) = 1
                    else if (rows(i) /= m%height) then
                        status(i) = 2
                    else if (f%depth /= depth) then
                        status(i) = 3
                    else if ((f%width + blk - 1) / blk /= m%width) then
                        status(i) = 4
                    else if (mod(f%offset, 512_i8) /= 0 .or. mod(pitch, 256_i8) /= 0) then
                        status(i) = 5
                    else if (f%offset < 0 .or. f%offset > limit .or. need > limit - f%offset) then
                        status(i) = 6
                    end if
                end associate
            end if
            if (status(i) /= 0) rc = rc + 1
        end do
    end function

    ! ---- C ABI -------------------------------------------------------------

    integer(c_int32_t) function wtl_available() bind(c, name='wombatvi_wtl_available_v1')
        !GCC$ ATTRIBUTES DLLEXPORT :: wtl_available
        wtl_available = 1
    end function

    integer(c_int32_t) function wtl_layout_c(d, l) bind(c, name='wombatvi_wtl_layout_v1')
        !GCC$ ATTRIBUTES DLLEXPORT :: wtl_layout_c
        type(wtl_desc), intent(in) :: d
        type(wtl_layout), intent(out) :: l
        wtl_layout_c = build(d, l)
    end function

    ! TEXTURE.NUKE P0.3: every data plane of a texture, as the console places
    ! them: the first plane in the format's console element size, then, for
    ! formats whose stencil the console keeps apart, a 1-byte stencil plane
    ! of the same extent, mips and mode at the next multiple of its own
    ! alignment. size = end of the last plane; alignment = the largest.
    ! mips 0 = the full chain (of width, height and, for 3D, depth). The
    ! format comes from the native table (texture_format.f90). Statuses: OK,
    ! INVALID (unknown format, refused extent), CAPACITY (out too small; count
    ! says how many are needed); on refusal nothing but count is set.
    integer(c_int32_t) function wtl_planes_c(t, out, capacity, count, size, alignment) &
        bind(c, name='wombatvi_wtl_planes_v1')
        !GCC$ ATTRIBUTES DLLEXPORT :: wtl_planes_c
        type(wtl_texture_desc), intent(in) :: t
        type(wtl_plane), intent(inout) :: out(*)
        integer(c_int32_t), value :: capacity
        integer(c_int32_t), intent(out) :: count
        integer(c_int64_t), intent(out) :: size, alignment
        integer(c_int32_t) :: f(4), rc, extent
        type(wtl_desc) :: d
        type(wtl_plane) :: p(2)
        integer(i4) :: n, i
        count = 0
        size = 0
        alignment = 0
        wtl_planes_c = INVALID
        if (t%dim < 1 .or. t%dim > 3) return
        if (t%width < 0 .or. t%height < 0 .or. t%depth_or_array < 0 .or. t%mips < 0) return
        if (wtf_format_c(t%format, f) /= 0) return
        if (f(3) == 0) return
        d%dim = t%dim
        d%width = t%width
        d%height = t%height
        d%depth = t%depth_or_array
        d%element_bytes = f(3)
        d%texel_block = f(2)
        d%samples = max(t%samples, 1)
        d%swizzle = t%swizzle
        d%reserved = 0
        d%mips = t%mips
        if (d%mips == 0) then
            extent = max(t%width, t%height, 1)
            if (t%dim == 3) extent = max(extent, t%depth_or_array)
            d%mips = bit_size(extent) - leadz(extent)
        end if
        n = 1
        if (f(4) /= 0) n = 2
        count = n
        if (capacity < n) then
            wtl_planes_c = CAPACITY
            return
        end if
        rc = build(d, p(1)%layout)
        if (rc /= OK) then
            count = 0
            wtl_planes_c = rc
            return
        end if
        p(1)%offset = 0
        p(1)%stencil = 0
        p(1)%reserved = 0
        if (n == 2) then
            d%element_bytes = 1
            rc = build(d, p(2)%layout)
            if (rc /= OK) then
                count = 0
                wtl_planes_c = rc
                return
            end if
            p(2)%offset = (p(1)%layout%size + p(2)%layout%alignment - 1) / p(2)%layout%alignment &
                * p(2)%layout%alignment
            p(2)%stencil = 1
            p(2)%reserved = 0
        end if
        do i = 1, n
            out(i) = p(i)
            alignment = max(alignment, p(i)%layout%alignment)
        end do
        size = p(n)%offset + p(n)%layout%size
        wtl_planes_c = OK
    end function

    ! Batched layouts; status(i) per entry; returns how many are valid.
    integer(c_int32_t) function wtl_layout_batch(n, d, l, status) bind(c, name='wombatvi_wtl_layout_batch_v1')
        !GCC$ ATTRIBUTES DLLEXPORT :: wtl_layout_batch
        integer(c_int32_t), value :: n
        type(wtl_desc), intent(in) :: d(*)
        type(wtl_layout), intent(out) :: l(*)
        integer(c_int32_t), intent(out) :: status(*)
        integer(i4) :: i
        wtl_layout_batch = 0
        do i = 1, n
            status(i) = build(d(i), l(i))
            if (status(i) == OK) wtl_layout_batch = wtl_layout_batch + 1
        end do
    end function

    integer(c_int32_t) function wtl_offset_c(l, mip, x, y, z, at) bind(c, name='wombatvi_wtl_offset_v1')
        !GCC$ ATTRIBUTES DLLEXPORT :: wtl_offset_c
        type(wtl_layout), intent(in) :: l
        integer(c_int32_t), value :: mip, x, y, z
        integer(c_int64_t), intent(out) :: at
        wtl_offset_c = element_offset(l, mip, x, y, z, at)
    end function

    integer(c_int64_t) function wtl_bytes_from_c(l, first) bind(c, name='wombatvi_wtl_bytes_from_v1')
        !GCC$ ATTRIBUTES DLLEXPORT :: wtl_bytes_from_c
        type(wtl_layout), intent(in) :: l
        integer(c_int32_t), value :: first
        wtl_bytes_from_c = bytes_from(l, first)
    end function

    integer(c_int32_t) function wtl_footprint_c(l, mip, slice, start, bytes) bind(c, name='wombatvi_wtl_footprint_v1')
        !GCC$ ATTRIBUTES DLLEXPORT :: wtl_footprint_c
        type(wtl_layout), intent(in) :: l
        integer(c_int32_t), value :: mip, slice
        integer(c_int64_t), intent(out) :: start, bytes
        wtl_footprint_c = footprint(l, mip, slice, start, bytes)
    end function

    integer(c_int32_t) function wtl_plan_c(t, t_start, v, v_start, out, cap, count) bind(c, name='wombatvi_wtl_plan_v1')
        !GCC$ ATTRIBUTES DLLEXPORT :: wtl_plan_c
        type(wtl_layout), intent(in) :: t, v
        integer(c_int64_t), value :: t_start, v_start
        type(wtl_copy), intent(inout) :: out(*)
        integer(c_int32_t), value :: cap
        integer(c_int32_t), intent(out) :: count
        wtl_plan_c = plan(t, t_start, v, v_start, out, cap, count)
    end function

    integer(c_int32_t) function wtl_detile_c(l, mip, slice, src, src_len, dst, dst_len, row_pitch, depth_pitch) &
        bind(c, name='wombatvi_wtl_detile_v1')
        !GCC$ ATTRIBUTES DLLEXPORT :: wtl_detile_c
        type(wtl_layout), intent(in) :: l
        integer(c_int32_t), value :: mip, slice
        integer(c_int64_t), value :: src_len, dst_len, row_pitch, depth_pitch
        integer(c_int8_t), intent(in) :: src(*)
        integer(c_int8_t), intent(inout) :: dst(*)
        if (src_len < 0 .or. dst_len < 0) then
            wtl_detile_c = INVALID
            return
        end if
        wtl_detile_c = detile(l, mip, slice, src, src_len, dst, dst_len, row_pitch, depth_pitch)
    end function

    integer(c_int32_t) function wtl_detile_check_c(l, mip, slice, src_len, dst_len, row_pitch, depth_pitch) &
        bind(c, name='wombatvi_wtl_detile_check_v1')
        !GCC$ ATTRIBUTES DLLEXPORT :: wtl_detile_check_c
        type(wtl_layout), intent(in) :: l
        integer(c_int32_t), value :: mip, slice
        integer(c_int64_t), value :: src_len, dst_len, row_pitch, depth_pitch
        wtl_detile_check_c = detile_check(l, mip, slice, src_len, dst_len, row_pitch, depth_pitch)
    end function

    integer(c_int32_t) function wtl_upload_check_c(l, first, mips, count, fp, rows, total, status) &
        bind(c, name='wombatvi_wtl_upload_check_v1')
        !GCC$ ATTRIBUTES DLLEXPORT :: wtl_upload_check_c
        type(wtl_layout), intent(in) :: l
        integer(c_int32_t), value :: first, mips, count
        type(wtl_footprint), intent(in) :: fp(*)
        integer(c_int32_t), intent(in) :: rows(*)
        integer(c_int64_t), value :: total
        integer(c_int32_t), intent(out) :: status(*)
        if (count < 0) then
            wtl_upload_check_c = INVALID
            return
        end if
        wtl_upload_check_c = upload_check(l, first, mips, count, fp(1:count), rows(1:count), total, status(1:count))
    end function
integer(c_int32_t) function wtl_tile_c(l, mip, slice, src, src_len, dst, dst_len, row_pitch, depth_pitch) &
        bind(c, name='wombatvi_wtl_tile_v1')
        !GCC$ ATTRIBUTES DLLEXPORT :: wtl_tile_c
        type(wtl_layout), intent(in) :: l
        integer(c_int32_t), value :: mip, slice
        integer(c_int64_t), value :: src_len, dst_len, row_pitch, depth_pitch
        integer(c_int8_t), intent(in) :: src(*)
        integer(c_int8_t), intent(inout) :: dst(*)
        if (src_len < 0 .or. dst_len < 0) then
            wtl_tile_c = INVALID
            return
        end if
        wtl_tile_c = tile(l, mip, slice, src, src_len, dst, dst_len, row_pitch, depth_pitch)
    end function

    integer(c_int32_t) function wtl_rx_offset_c(l, pipes, x, y, z, at) bind(c, name='wombatvi_wtl_render_xor_offset_v1')
        !GCC$ ATTRIBUTES DLLEXPORT :: wtl_rx_offset_c
        type(wtl_layout), intent(in) :: l
        integer(c_int32_t), value :: pipes, x, y, z
        integer(c_int64_t), intent(out) :: at
        integer(i4) :: k
        at = 0
        wtl_rx_offset_c = INVALID
        if (x < 0 .or. y < 0 .or. z < 0 .or. x >= l%desc%width .or. y >= l%desc%height .or. z >= l%slices) return
        k = rx_config(l, pipes)
        wtl_rx_offset_c = UNSUPPORTED
        if (k == 0) return
        at = rx_offset(k, x, y)
        wtl_rx_offset_c = OK
    end function

    integer(c_int32_t) function wtl_rx_detile_c(l, pipes, mip, slice, src, src_len, dst, dst_len, row_pitch) &
        bind(c, name='wombatvi_wtl_render_xor_detile_v1')
        !GCC$ ATTRIBUTES DLLEXPORT :: wtl_rx_detile_c
        type(wtl_layout), intent(in) :: l
        integer(c_int32_t), value :: pipes, mip, slice
        integer(c_int64_t), value :: src_len, dst_len, row_pitch
        integer(c_int8_t), intent(inout) :: src(*), dst(*)
        if (src_len < 0 .or. dst_len < 0) then
            wtl_rx_detile_c = INVALID
            return
        end if
        wtl_rx_detile_c = rx_copy(l, pipes, mip, slice, src, src_len, dst, dst_len, row_pitch, .false.)
    end function

    integer(c_int32_t) function wtl_rx_tile_c(l, pipes, mip, slice, src, src_len, dst, dst_len, row_pitch) &
        bind(c, name='wombatvi_wtl_render_xor_tile_v1')
        !GCC$ ATTRIBUTES DLLEXPORT :: wtl_rx_tile_c
        type(wtl_layout), intent(in) :: l
        integer(c_int32_t), value :: pipes, mip, slice
        integer(c_int64_t), value :: src_len, dst_len, row_pitch
        integer(c_int8_t), intent(inout) :: src(*), dst(*)
        if (src_len < 0 .or. dst_len < 0) then
            wtl_rx_tile_c = INVALID
            return
        end if
        wtl_rx_tile_c = rx_copy(l, pipes, mip, slice, dst, dst_len, src, src_len, row_pitch, .true.)
    end function
integer(c_int32_t) function wtl_detile_plan_c(l, mip, slice, rows, rows_cap, runs, runs_cap, n_rows, n_runs) &
        bind(c, name='wombatvi_wtl_detile_plan_v1')
        !GCC$ ATTRIBUTES DLLEXPORT :: wtl_detile_plan_c
        type(wtl_layout), intent(in) :: l
        integer(c_int32_t), value :: mip, slice, rows_cap, runs_cap
        integer(c_int64_t), intent(inout) :: rows(*), runs(2, *)
        integer(c_int32_t), intent(out) :: n_rows, n_runs
        if (rows_cap < 0 .or. runs_cap < 0) then
            n_rows = 0
            n_runs = 0
            wtl_detile_plan_c = INVALID
            return
        end if
        wtl_detile_plan_c = detile_plan(l, mip, slice, rows, rows_cap, runs, runs_cap, n_rows, n_runs)
    end function
end module
