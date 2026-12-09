! SPDX-License-Identifier: AGPL-3.0-or-later
! BCPack endpoint/index serialization. The output remains BC-compressed.
module wombatvi_bcpack_bits
    use, intrinsic :: iso_c_binding, only: c_int8_t, c_int32_t, c_int64_t
    implicit none
    private
    public :: serialize_blocks, plain_blocks, lanes_decode, decode_stream

    type, bind(c) :: block_fields
        integer(c_int8_t) :: ep(8), ix(32)
    end type

    integer(c_int64_t), parameter :: color_code(0:3) = [0, 2, 3, 1]
    integer(c_int64_t), parameter :: alpha_code(0:7) = [0, 2, 3, 4, 5, 6, 7, 1]

    integer(c_int64_t), parameter :: h_color = int(z'84108410', c_int64_t)  ! 5/6/5 top bits, both endpoints
    integer(c_int64_t), parameter :: h_alpha = int(z'8080', c_int64_t)
    integer(c_int64_t), parameter :: h_ix2 = int(z'AAAAAAAA', c_int64_t)
    integer(c_int64_t), parameter :: lo_ix2 = int(z'55555555', c_int64_t)
    integer(c_int64_t), parameter :: h_ix3 = int(z'924924924924', c_int64_t)
    integer(c_int64_t), parameter :: one_ix3 = int(z'249249249249', c_int64_t)
    integer(c_int64_t), parameter :: byte = 255_c_int64_t
    integer(c_int8_t), parameter :: mold(1) = 0_c_int8_t
    ! spread(a): bit k of a at bit 2k (the paired formats' interleaved references).
    integer(c_int64_t), parameter :: spread(0:15) = [0, 1, 4, 5, 16, 17, 20, 21, 64, 65, 68, 69, 80, 81, 84, 85]

contains

    pure integer(c_int64_t) function endpoint(rgb) result(v)
        integer(c_int8_t), intent(in) :: rgb(3)
        v = ior(shiftl(int(ibits(rgb(1), 0, 5), c_int64_t), 11), &
                ior(shiftl(int(ibits(rgb(2), 0, 6), c_int64_t), 5), int(ibits(rgb(3), 0, 5), c_int64_t)))
    end function

    pure integer(c_int64_t) function color(ep, ix) result(v)
        integer(c_int8_t), intent(in) :: ep(6), ix(16)
        integer :: p
        v = ior(endpoint(ep(1:3)), shiftl(endpoint(ep(4:6)), 16))
        !GCC$ unroll 16
        do p = 1, 16
            v = ior(v, shiftl(color_code(ibits(ix(p), 0, 2)), 32 + 2 * (p - 1)))
        end do
    end function

    pure integer(c_int64_t) function alpha(ep, ix) result(v)
        integer(c_int8_t), intent(in) :: ep(2), ix(16)
        integer :: p
        v = ior(ieor(iand(int(ep(1), c_int64_t), 255_c_int64_t), 128_c_int64_t), &
          shiftl(ieor(iand(int(ep(2), c_int64_t), 255_c_int64_t), 128_c_int64_t), 8))
        !GCC$ unroll 16
        do p = 1, 16
            v = ior(v, shiftl(alpha_code(ibits(ix(p), 0, 3)), 16 + 3 * (p - 1)))
        end do
    end function

    pure subroutine write_le(v, dst)
        integer(c_int64_t), intent(in) :: v
        integer(c_int8_t), intent(out) :: dst(8)
        integer :: p, b
        !GCC$ unroll 8
        do p = 1, 8
            b = int(ibits(v, 8 * (p - 1), 8))
            dst(p) = int(merge(b, b - 256, b < 128), c_int8_t)
        end do
    end subroutine

    integer(c_int32_t) function serialize_blocks(bc, count, fields, bytes, dst) &
        bind(c, name='wombatvi_bcpack_serialize_v1') result(rc)
        !GCC$ ATTRIBUTES DLLEXPORT :: serialize_blocks
        integer(c_int32_t), value :: bc, count
        integer(c_int64_t), value :: bytes
        type(block_fields), intent(in) :: fields(*)
        integer(c_int8_t), intent(out) :: dst(*)
        integer(c_int64_t) :: i, at, stride

        rc = -1
        select case (bc)
        case (1, 4)
            stride = 8
        case (3, 5)
            stride = 16
        case default
            return
        end select
        if (count < 0 .or. bytes /= stride * count) return
        do i = 1, count
            at = 1 + (i - 1) * stride
            associate (ep => fields(i)%ep, ix => fields(i)%ix)
                select case (bc)
                case (1)
                    call write_le(color(ep(1:6), ix(1:16)), dst(at:at+7))
                case (3)
                    call write_le(alpha(ep(7:8), ix(1:16)), dst(at:at+7))
                    call write_le(color(ep(1:6), ix(17:32)), dst(at+8:at+15))
                case (4)
                    call write_le(alpha(ep(1:2), ix(1:16)), dst(at:at+7))
                case (5)
                    call write_le(alpha(ep(1:2), ix(1:16)), dst(at:at+7))
                    call write_le(alpha(ep(3:4), ix(17:32)), dst(at+8:at+15))
                end select
            end associate
        end do
        rc = 0
    end function

    ! ------------------------------------------------------------------
    ! BC1/3/4/5 records (the entropy lanes' output) to BC blocks: residual
    ! unpacking, endpoint/index references into the 256-block history or
    ! the format dictionary, the sum modulo each element's width, and the
    ! serialization above. All byte values are unsigned 0-255 held in int8.

    ! Each block is held packed, in the bit positions of its BC encoding
    ! before the index code mapping:
    !   colour endpoints  r0<<11|g0<<5|b0 | (r1<<11|g1<<5|b1)<<16   (32 bits)
    !   alpha endpoints   e0 | e1<<8                                (16 bits)
    !   colour indices    16 x 2 bits, pixel p at bit 2p            (32 bits)
    !   alpha indices     16 x 3 bits, pixel p at bit 3p            (48 bits)
    ! Sums modulo each field's width are then one bit-parallel add (madd)
    ! per word: the fields' top bits are added without carry by XOR. No word
    ! exceeds 48 bits, so no signed 64-bit add can overflow. Endpoint and
    ! index parts are separate words because they have separate references.

    pure integer(c_int64_t) function u8(b)
        integer(c_int8_t), intent(in) :: b
        u8 = iand(int(b, c_int64_t), byte)
    end function

    ! Zigzag residual modulo the field mask m.
    pure integer(c_int64_t) function zz(x, m)
        integer(c_int64_t), intent(in) :: x, m
        zz = iand(ieor(shiftr(x, 1), -iand(x, 1_c_int64_t)), m)
    end function

    ! Field-wise sum modulo each field's width; h marks the fields' top bits.
    pure integer(c_int64_t) function madd(a, b, h)
        integer(c_int64_t), intent(in) :: a, b, h
        madd = ieor(iand(a, not(h)) + iand(b, not(h)), iand(ieor(a, b), h))
    end function

    pure integer(c_int64_t) function endpoint565(r, g, b)
        integer(c_int64_t), intent(in) :: r, g, b
        endpoint565 = ior(ior(shiftl(iand(r, 31_c_int64_t), 11), shiftl(iand(g, 63_c_int64_t), 5)), iand(b, 31_c_int64_t))
    end function

    ! BC1 colour codes [0, 2, 3, 1] on 16 2-bit indices: (h, l) -> (h ^ l, h).
    pure integer(c_int64_t) function color_codes(x)
        integer(c_int64_t), intent(in) :: x
        color_codes = ior(ieor(iand(x, h_ix2), shiftl(iand(x, lo_ix2), 1)), shiftr(iand(x, h_ix2), 1))
    end function

    ! BC4 alpha codes [0, 2, 3, 4, 5, 6, 7, 1] on 16 3-bit indices: x + 1
    ! modulo 8, with the low bit flipped where that gives 0 or 1.
    pure integer(c_int64_t) function alpha_codes(x)
        integer(c_int64_t), intent(in) :: x
        integer(c_int64_t) :: y
        y = madd(x, one_ix3, h_ix3)
        alpha_codes = ieor(y, iand(not(ior(shiftr(y, 1), shiftr(y, 2))), one_ix3))
    end function

    ! A zigzag colour endpoint residual, packed 5/6/5 (small enough to be
    ! inlined into the per-format loops; a 6-byte helper was not).
    pure integer(c_int64_t) function endpoint_residual(r, g, b)
        integer(c_int8_t), intent(in) :: r, g, b
        endpoint_residual = endpoint565(zz(u8(r), 31_c_int64_t), zz(u8(g), 63_c_int64_t), zz(u8(b), 31_c_int64_t))
    end function

    ! The paired formats' reference bytes: low nibbles bit-interleaved.
    pure integer(c_int64_t) function interleaved(a, b)
        integer(c_int8_t), intent(in) :: a, b
        interleaved = ior(spread(iand(u8(a), 15_c_int64_t)), shiftl(spread(iand(u8(b), 15_c_int64_t)), 1))
    end function

    ! Dictionary entries, packed (bytes are unsigned; each is reduced to its width).
    pure integer(c_int64_t) function dict_color(e)
        integer(c_int8_t), intent(in) :: e(6)
        dict_color = ior(endpoint565(u8(e(1)), u8(e(2)), u8(e(3))), shiftl(endpoint565(u8(e(4)), u8(e(5)), u8(e(6))), 16))
    end function

    pure integer(c_int64_t) function dict_ix(x, bits)
        integer(c_int8_t), intent(in) :: x(16)
        integer, intent(in) :: bits
        integer :: p
        dict_ix = 0
        do p = 0, 15
            dict_ix = ior(dict_ix, shiftl(iand(u8(x(p + 1)), shiftl(1_c_int64_t, bits) - 1), bits * p))
        end do
    end function

    pure integer(c_int64_t) function pairs8(s, pp)
        integer(c_int8_t), intent(in) :: s(8)
        integer(c_int64_t), intent(in) :: pp(0:63)
        integer :: k
        pairs8 = 0
        do k = 0, 7
            pairs8 = ior(pairs8, shiftl(pp(iand(u8(s(k + 1)), 63_c_int64_t)), 6 * k))
        end do
    end function

    pure integer(c_int64_t) function quads4(s, qs)
        integer(c_int8_t), intent(in) :: s(4)
        integer(c_int64_t), intent(in) :: qs(0:255)
        quads4 = ior(ior(qs(u8(s(1))), shiftl(qs(u8(s(2))), 4)), ior(shiftl(qs(u8(s(3))), 16), shiftl(qs(u8(s(4))), 20)))
    end function

    ! A reference r from block i: 0 none, positive a history slot + 1,
    ! negative a dictionary index; counts the kinds.
    pure subroutine refer(r, i, counts, k)
        integer(c_int64_t), intent(in) :: r, i
        integer(c_int64_t), intent(inout) :: counts(3)
        integer(c_int64_t), intent(out) :: k
        if (r == 0) then
            counts(1) = counts(1) + 1
            k = 0
        else if (r <= i) then
            counts(2) = counts(2) + 1
            k = iand(i - r, byte) + 1
        else
            counts(3) = counts(3) + 1
            k = i - r
        end if
    end subroutine

    ! Endpoint and index references of block i from its first record bytes.
    pure subroutine references_of(d, ixr, ep_ref, ix_ref)
        integer(c_int64_t), intent(in) :: d, ixr
        integer(c_int64_t), intent(out) :: ep_ref, ix_ref
        ep_ref = iand(ixr + iand(ieor(shiftr(d, 1), -iand(d, 1_c_int64_t)), byte), byte)
        ix_ref = ixr
    end subroutine

    pure subroutine run_bc1(blocks, rec, dict, ndict, qs, counts, dst, rc)
        integer(c_int64_t), intent(in) :: blocks, ndict, qs(0:255)
        integer(c_int8_t), intent(in) :: rec(12, 0:blocks - 1)
        type(block_fields), intent(in) :: dict(*)
        integer(c_int64_t), intent(inout) :: counts(3)
        integer(c_int8_t), intent(inout) :: dst(8, 0:blocks - 1)
        integer(c_int32_t), intent(out) :: rc
        integer(c_int64_t) :: hep(0:255), hix(0:255), i, ep, ix, re, ri, k
        rc = -3
        do i = 0, blocks - 1
            call references_of(u8(rec(1, i)), u8(rec(2, i)), re, ri)
            ep = ior(endpoint_residual(rec(3, i), rec(4, i), rec(5, i)), &
                shiftl(endpoint_residual(rec(6, i), rec(7, i), rec(8, i)), 16))
            ix = quads4(rec(9:12, i), qs)
            call refer(re, i, counts, k)
            if (k > 0) then
                ep = madd(ep, hep(k - 1), h_color)
            else if (k < 0) then
                if (-k > ndict) return
                ep = madd(ep, dict_color(dict(-k)%ep(1:6)), h_color)
            end if
            call refer(ri, i, counts, k)
            if (k > 0) then
                ix = madd(ix, hix(k - 1), h_ix2)
            else if (k < 0) then
                if (-k > ndict) return
                ix = madd(ix, dict_ix(dict(-k)%ix(1:16), 2), h_ix2)
            end if
            hep(iand(i, byte)) = ep
            hix(iand(i, byte)) = ix
            dst(:, i) = transfer(ior(ep, shiftl(color_codes(ix), 32)), mold, 8)
        end do
        rc = 0
    end subroutine

    pure subroutine run_bc4(blocks, rec, dict, ndict, pp, counts, dst, rc)
        integer(c_int64_t), intent(in) :: blocks, ndict, pp(0:63)
        integer(c_int8_t), intent(in) :: rec(12, 0:blocks - 1)
        type(block_fields), intent(in) :: dict(*)
        integer(c_int64_t), intent(inout) :: counts(3)
        integer(c_int8_t), intent(inout) :: dst(8, 0:blocks - 1)
        integer(c_int32_t), intent(out) :: rc
        integer(c_int64_t) :: hep(0:255), hix(0:255), i, ep, ix, re, ri, k
        rc = -3
        do i = 0, blocks - 1
            call references_of(u8(rec(1, i)), u8(rec(2, i)), re, ri)
            ep = ior(zz(u8(rec(3, i)), byte), shiftl(zz(u8(rec(4, i)), byte), 8))
            ix = pairs8(rec(5:12, i), pp)
            call refer(re, i, counts, k)
            if (k > 0) then
                ep = madd(ep, hep(k - 1), h_alpha)
            else if (k < 0) then
                if (-k > ndict) return
                ep = madd(ep, ior(u8(dict(-k)%ep(1)), shiftl(u8(dict(-k)%ep(2)), 8)), h_alpha)
            end if
            call refer(ri, i, counts, k)
            if (k > 0) then
                ix = madd(ix, hix(k - 1), h_ix3)
            else if (k < 0) then
                if (-k > ndict) return
                ix = madd(ix, dict_ix(dict(-k)%ix(1:16), 3), h_ix3)
            end if
            hep(iand(i, byte)) = ep
            hix(iand(i, byte)) = ix
            dst(:, i) = transfer(ior(ieor(ep, h_alpha), shiftl(alpha_codes(ix), 16)), mold, 8)
        end do
        rc = 0
    end subroutine

    ! BC3: endpoints alpha e0|e1<<8 | colour<<16 (48 bits); indices alpha
    ! (48 bits) and colour (32 bits) in two words.
    pure subroutine run_bc3(blocks, rec, dict, ndict, pp, qs, counts, dst, rc)
        integer(c_int64_t), intent(in) :: blocks, ndict, pp(0:63), qs(0:255)
        integer(c_int8_t), intent(in) :: rec(24, 0:blocks - 1)
        type(block_fields), intent(in) :: dict(*)
        integer(c_int64_t), intent(inout) :: counts(3)
        integer(c_int8_t), intent(inout) :: dst(16, 0:blocks - 1)
        integer(c_int32_t), intent(out) :: rc
        integer(c_int64_t), parameter :: h_ep = ior(h_alpha, shiftl(h_color, 16))
        integer(c_int64_t) :: hep(0:255), hax(0:255), hcx(0:255), i, ep, ax, cx, re, ri, k
        rc = -3
        do i = 0, blocks - 1
            call references_of(interleaved(rec(1, i), rec(2, i)), interleaved(rec(3, i), rec(4, i)), re, ri)
            ep = ior(ior(zz(u8(rec(5, i)), byte), shiftl(zz(u8(rec(6, i)), byte), 8)), &
                shiftl(ior(endpoint_residual(rec(15, i), rec(17, i), rec(19, i)), &
                shiftl(endpoint_residual(rec(16, i), rec(18, i), rec(20, i)), 16)), 16))
            ax = pairs8(rec(7:14, i), pp)
            cx = quads4(rec(21:24, i), qs)
            call refer(re, i, counts, k)
            if (k > 0) then
                ep = madd(ep, hep(k - 1), h_ep)
            else if (k < 0) then
                if (-k > ndict) return
                ep = madd(ep, ior(ior(u8(dict(-k)%ep(7)), shiftl(u8(dict(-k)%ep(8)), 8)), &
                    shiftl(dict_color(dict(-k)%ep(1:6)), 16)), h_ep)
            end if
            call refer(ri, i, counts, k)
            if (k > 0) then
                ax = madd(ax, hax(k - 1), h_ix3)
                cx = madd(cx, hcx(k - 1), h_ix2)
            else if (k < 0) then
                if (-k > ndict) return
                ax = madd(ax, dict_ix(dict(-k)%ix(1:16), 3), h_ix3)
                cx = madd(cx, dict_ix(dict(-k)%ix(17:32), 2), h_ix2)
            end if
            hep(iand(i, byte)) = ep
            hax(iand(i, byte)) = ax
            hcx(iand(i, byte)) = cx
            dst(1:8, i) = transfer(ior(ieor(iand(ep, 65535_c_int64_t), h_alpha), shiftl(alpha_codes(ax), 16)), mold, 8)
            dst(9:16, i) = transfer(ior(shiftr(ep, 16), shiftl(color_codes(cx), 32)), mold, 8)
        end do
        rc = 0
    end subroutine

    ! BC5: endpoints e0|e1<<8 (red) | (e0|e1<<8)<<16 (green); indices in two 48-bit words.
    pure subroutine run_bc5(blocks, rec, dict, ndict, pp, counts, dst, rc)
        integer(c_int64_t), intent(in) :: blocks, ndict, pp(0:63)
        integer(c_int8_t), intent(in) :: rec(24, 0:blocks - 1)
        type(block_fields), intent(in) :: dict(*)
        integer(c_int64_t), intent(inout) :: counts(3)
        integer(c_int8_t), intent(inout) :: dst(16, 0:blocks - 1)
        integer(c_int32_t), intent(out) :: rc
        integer(c_int64_t), parameter :: h_ep = ior(h_alpha, shiftl(h_alpha, 16))
        integer(c_int64_t) :: hep(0:255), hx0(0:255), hx1(0:255), i, ep, x0, x1, re, ri, k
        rc = -3
        do i = 0, blocks - 1
            call references_of(interleaved(rec(1, i), rec(2, i)), interleaved(rec(3, i), rec(4, i)), re, ri)
            ep = ior(ior(zz(u8(rec(5, i)), byte), shiftl(zz(u8(rec(6, i)), byte), 8)), &
                ior(shiftl(zz(u8(rec(7, i)), byte), 16), shiftl(zz(u8(rec(8, i)), byte), 24)))
            x0 = pairs8(rec(9:16, i), pp)
            x1 = pairs8(rec(17:24, i), pp)
            call refer(re, i, counts, k)
            if (k > 0) then
                ep = madd(ep, hep(k - 1), h_ep)
            else if (k < 0) then
                if (-k > ndict) return
                ep = madd(ep, ior(ior(u8(dict(-k)%ep(1)), shiftl(u8(dict(-k)%ep(2)), 8)), &
                    ior(shiftl(u8(dict(-k)%ep(3)), 16), shiftl(u8(dict(-k)%ep(4)), 24))), h_ep)
            end if
            call refer(ri, i, counts, k)
            if (k > 0) then
                x0 = madd(x0, hx0(k - 1), h_ix3)
                x1 = madd(x1, hx1(k - 1), h_ix3)
            else if (k < 0) then
                if (-k > ndict) return
                x0 = madd(x0, dict_ix(dict(-k)%ix(1:16), 3), h_ix3)
                x1 = madd(x1, dict_ix(dict(-k)%ix(17:32), 3), h_ix3)
            end if
            hep(iand(i, byte)) = ep
            hx0(iand(i, byte)) = x0
            hx1(iand(i, byte)) = x1
            dst(1:8, i) = transfer(ior(ieor(iand(ep, 65535_c_int64_t), h_alpha), shiftl(alpha_codes(x0), 16)), mold, 8)
            dst(9:16, i) = transfer(ior(ieor(shiftr(ep, 16), h_alpha), shiftl(alpha_codes(x1), 16)), mold, 8)
        end do
        rc = 0
    end subroutine

    integer(c_int32_t) function plain_blocks(bc, blocks, records, record_bytes, dictionary, dictionary_count, &
        rank_pairs, rank_quads, references, bytes, dst) bind(c, name='wombatvi_bcpack_plain_v1') result(rc)
        !GCC$ ATTRIBUTES DLLEXPORT :: plain_blocks
        integer(c_int32_t), value :: bc, dictionary_count
        integer(c_int64_t), value :: blocks, record_bytes, bytes
        integer(c_int8_t), intent(in) :: records(*), rank_pairs(0:63), rank_quads(0:255)
        type(block_fields), intent(in) :: dictionary(*)
        integer(c_int64_t), intent(inout) :: references(3)
        integer(c_int8_t), intent(inout) :: dst(*)
        integer(c_int64_t) :: pp(0:63), qs(0:255), counts(3), stride, block, v, ndict
        integer :: x

        rc = -1
        select case (bc)
        case (1, 4)
            block = 8; stride = 12
        case (3, 5)
            block = 16; stride = 24
        case default
            return
        end select
        rc = -2
        if (blocks < 1 .or. record_bytes /= stride * blocks .or. bytes /= block * blocks) return
        if (dictionary_count < 0) return
        ndict = dictionary_count
        ! Rank tables, spread to their pixels: a pair (low 3 bits, bits 4-6)
        ! to 6 bits; a 2x2 quad's 4 x 2 bits to pixels 0,1 and 4,5.
        do x = 0, 63
            v = u8(rank_pairs(x))
            pp(x) = ior(iand(v, 7_c_int64_t), shiftl(ibits(v, 4, 3), 3))
        end do
        do x = 0, 255
            v = u8(rank_quads(x))
            qs(x) = ior(iand(v, 15_c_int64_t), shiftl(shiftr(v, 4), 8))
        end do
        counts = 0
        select case (bc)
        case (1)
            call run_bc1(blocks, records, dictionary, ndict, qs, counts, dst, rc)
        case (3)
            call run_bc3(blocks, records, dictionary, ndict, pp, qs, counts, dst, rc)
        case (4)
            call run_bc4(blocks, records, dictionary, ndict, pp, counts, dst, rc)
        case (5)
            call run_bc5(blocks, records, dictionary, ndict, pp, counts, dst, rc)
        end select
        references = references + counts
    end function

    ! ------------------------------------------------------------------
    ! The entropy lanes: up to 16 rANS lanes, one per record field, each a
    ! sequence of fragments (header byte, 1- or 2-byte length, payload).
    ! Input bytes are handed out in a fixed schedule: each round the lanes
    ! step in order and at most 8 bytes are taken between them. A lane that
    ! has delivered its symbol for the current position waits for the rest.
    ! Each lane is sequential; only the schedule interleaves them.
    ! Records: blocks x (lanes * per) symbols; lane j's p-th symbol of a block
    ! at j * per + p. Status: 0, -1 arguments, -4 the stream ends early or is
    ! corrupt (no lane can read or deliver for four rounds).
    integer(c_int32_t) function lanes_decode(lanes, widths, per, blocks, input, input_size, freq, start, bucket, &
        recip, records, record_bytes) bind(c, name='wombatvi_bcpack_lanes_v1') result(rc)
        !GCC$ ATTRIBUTES DLLEXPORT :: lanes_decode
        integer(c_int32_t), value :: lanes, per
        integer(c_int64_t), value :: blocks, input_size, record_bytes
        integer(c_int8_t), intent(in) :: widths(*), input(*), bucket(0:255, 0:127)
        integer(c_int32_t), intent(in) :: freq(0:8, 0:127), start(0:9, 0:127)
        integer(c_int64_t), intent(in) :: recip(0:8, 0:127)
        integer(c_int8_t), intent(inout) :: records(*)
        integer(c_int64_t), parameter :: low = shiftl(1_c_int64_t, 24), mask32 = int(z'FFFFFFFF', c_int64_t)
        integer, parameter :: round_bytes = 8
        integer(c_int64_t) :: x(0:15), left(0:15), xx, slot, off, q, f, rem, rd, pos, total, at, stride
        integer :: width(0:15), phase(0:15), model(0:15), latch(0:15), out(0:15)
        logical :: long(0:15), reset(0:15), need(0:15), stalled(0:15), moved, waiting
        integer :: j, b, m, bk, taken, before, idle, done, full, sym

        rc = -1
        if (lanes < 1 .or. lanes > 16 .or. per < 1 .or. blocks < 1 .or. input_size < 0) return
        stride = int(lanes, c_int64_t) * per
        if (record_bytes /= stride * blocks) return
        do j = 0, lanes - 1
            width(j) = int(widths(j + 1))
            if (width(j) < 3 .or. width(j) > 7) return
        end do
        x = 0; left = 0; phase = 0; model = 0; latch = -1; out = -1
        long = .false.; reset = .false.; need = .true.; stalled = .false.
        full = shiftl(1, lanes) - 1
        rd = 0; pos = 0; done = 0; idle = 0; at = 1
        total = blocks * per
        rc = -4
        do while (pos < total)
            taken = 0
            moved = .false.
            do j = 0, lanes - 1
                before = taken
                if (.not. stalled(j)) then
                    if (phase(j) /= 3) then
                        ! Header and length bytes.
                        if (latch(j) >= 0) then
                            b = latch(j)
                            latch(j) = -1
                            need(j) = .true.
                            select case (phase(j))
                            case (0)
                                ! The top two bits shrink the alphabet; width >= 3.
                                model(j) = (width(j) - shiftr(b, 6)) * 16 + iand(b, 15)
                                reset(j) = btest(b, 4)
                                long(j) = btest(b, 5)
                                left(j) = 0
                                phase(j) = 1
                            case (1)
                                if (long(j)) then
                                    left(j) = b
                                    phase(j) = 2
                                else
                                    left(j) = b + 1
                                    phase(j) = 3
                                end if
                            case default
                                left(j) = ior(shiftl(int(b, c_int64_t), 8), left(j)) + 257
                                phase(j) = 3
                            end select
                        end if
                    else
                        xx = x(j)
                        if (xx < low .and. latch(j) >= 0) then
                            left(j) = iand(left(j) - 1, mask32)
                            xx = ior(shiftl(xx, 8), int(latch(j), c_int64_t))
                            latch(j) = -1
                        end if
                        need(j) = left(j) /= 0 .and. latch(j) < 0
                        if (xx > low) then
                            m = model(j)
                            slot = iand(xx, 65535_c_int64_t)
                            ! The last bucket starting at or below the slot.
                            bk = int(u8(bucket(int(shiftr(slot, 8)), m)))
                            do while (start(bk + 1, m) <= slot)
                                bk = bk + 1
                            end do
                            if (bk == 0) then
                                ! Symbol 0 owns slots 1 .. f(0) - 1.
                                sym = 0
                                f = int(freq(0, m), c_int64_t) - 1
                                rem = slot - 1
                            else
                                ! Exact division by the reciprocal below 2^16.
                                off = slot - start(bk, m)
                                q = shiftr(off * recip(bk, m), 32)
                                f = freq(bk, m)
                                sym = shiftl(1, bk - 1) + int(q)
                                rem = off - q * f
                            end if
                            x(j) = iand(shiftr(xx, 16) * iand(f, mask32) + rem, mask32)
                            out(j) = sym
                        else if (left(j) /= 0) then
                            ! At exactly 2^24 the lane neither reads nor decodes again.
                            x(j) = xx
                        else
                            ! The fragment ends; a byte read in this step does not reach the state.
                            phase(j) = 0
                            need(j) = latch(j) < 0
                            if (reset(j)) x(j) = 0
                        end if
                    end if
                end if
                waiting = out(j) >= 0 .and. btest(done, j)
                if (need(j) .and. .not. waiting .and. taken < round_bytes) then
                    ! Past the end nothing arrives.
                    if (rd < input_size) then
                        rd = rd + 1
                        latch(j) = int(u8(input(rd)))
                        taken = taken + 1
                    end if
                end if
                stalled(j) = (need(j) .and. before >= round_bytes) .or. waiting
                if (.not. stalled(j) .and. out(j) >= 0) then
                    records(at + j * per) = int(merge(out(j), out(j) - 256, out(j) < 128), c_int8_t)
                    out(j) = -1
                    done = ibset(done, j)
                    moved = .true.
                end if
            end do
            if (done == full) then
                pos = pos + 1
                if (mod(pos, int(per, c_int64_t)) == 0) then
                    at = at + stride - per + 1
                else
                    at = at + 1
                end if
                done = 0
                moved = .true.
            end if
            if (taken > 0 .or. moved) then
                idle = 0
            else
                idle = idle + 1
            end if
            if (idle > 3) return
        end do
        rc = 0
    end function

    ! ------------------------------------------------------------------
    ! One BC1/3/4/5 stream: entropy lanes into the caller's scratch records,
    ! then reconstruction into dst. The lane layout is the format's. Status
    ! as the two stages: -1 format/arguments, -2 sizes, -3 a reference past
    ! the dictionary, -4 the stream ends early or is corrupt. On failure dst
    ! may be partly written and must be discarded.
    integer(c_int32_t) function decode_stream(bc, input, input_size, freq, start, bucket, recip, dictionary, &
        dictionary_count, rank_pairs, rank_quads, references, scratch, scratch_bytes, bytes, dst) &
        bind(c, name='wombatvi_bcpack_decode_v1') result(rc)
        !GCC$ ATTRIBUTES DLLEXPORT :: decode_stream
        integer(c_int32_t), value :: bc, dictionary_count
        integer(c_int64_t), value :: input_size, scratch_bytes, bytes
        integer(c_int8_t), intent(in) :: input(*), bucket(0:255, 0:127), rank_pairs(0:63), rank_quads(0:255)
        integer(c_int32_t), intent(in) :: freq(0:8, 0:127), start(0:9, 0:127)
        integer(c_int64_t), intent(in) :: recip(0:8, 0:127)
        type(block_fields), intent(in) :: dictionary(*)
        integer(c_int64_t), intent(inout) :: references(3)
        integer(c_int8_t), intent(inout) :: scratch(*), dst(*)
        integer(c_int8_t), parameter :: w1(12) = int([7, 7, 4, 5, 4, 4, 5, 4, 7, 7, 7, 7], c_int8_t)
        integer(c_int8_t), parameter :: w3(12) = int([3, 3, 7, 5, 5, 5, 5, 4, 5, 4, 7, 7], c_int8_t)
        integer(c_int8_t), parameter :: w4(12) = int([7, 7, 7, 7, 5, 5, 5, 5, 5, 5, 5, 5], c_int8_t)
        integer(c_int8_t), parameter :: w5(12) = int([3, 3, 7, 7, 5, 5, 5, 5, 5, 5, 5, 5], c_int8_t)
        integer(c_int8_t) :: widths(12)
        integer(c_int32_t) :: per
        integer(c_int64_t) :: block, blocks

        rc = -1
        select case (bc)
        case (1)
            widths = w1; per = 1; block = 8
        case (3)
            widths = w3; per = 2; block = 16
        case (4)
            widths = w4; per = 1; block = 8
        case (5)
            widths = w5; per = 2; block = 16
        case default
            return
        end select
        rc = -2
        if (bytes < block .or. mod(bytes, block) /= 0) return
        blocks = bytes / block
        if (scratch_bytes /= blocks * 12 * per) return
        rc = lanes_decode(12_c_int32_t, widths, per, blocks, input, input_size, freq, start, bucket, recip, &
            scratch, scratch_bytes)
        if (rc /= 0) return
        rc = plain_blocks(bc, blocks, scratch, scratch_bytes, dictionary, dictionary_count, rank_pairs, rank_quads, &
            references, bytes, dst)
    end function
end module
