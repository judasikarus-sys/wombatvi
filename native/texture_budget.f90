! SPDX-License-Identifier: AGPL-3.0-or-later
module fox_texture_budget
  use iso_c_binding
  implicit none
contains
  subroutine budget(limits, available) bind(C, name="fox_texture_budget_f90")
    integer(c_int64_t), intent(in) :: limits(6)
    integer(c_int64_t), intent(out) :: available(2)
    integer(c_int64_t) :: room
    ! Saturating subtraction in stages avoids overflow. Units are bytes.
    room = max(0_c_int64_t, limits(1)-limits(2))
    room = max(0_c_int64_t, room-limits(3))
    room = max(0_c_int64_t, room-limits(4))
    available(1) = min(limits(5),limits(6))
    available(2) = room
  end subroutine
end module
