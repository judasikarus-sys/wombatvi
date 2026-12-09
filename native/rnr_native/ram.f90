! SPDX-License-Identifier: AGPL-3.0-or-later
module wombatvi_ram_room
  use iso_c_binding
  implicit none
contains
  function wb_ram_room_f(configured, available, reserve, resident, staging, inflight, pressure) &
      result(room) bind(C, name="wb_ram_room_f")
    integer(c_int64_t), value :: configured, available, reserve, resident, staging, inflight
    integer(c_int32_t), value :: pressure
    integer(c_int64_t) :: room, cap, phys
    room = 0_c_int64_t
    if (pressure /= 0) return
    ! Subtract saturating, avoiding overflowing sums. Resident counts against
    ! configured capacity, not available physical RAM (already occupied).
    cap = configured - min(configured, resident)
    phys = available - min(available, reserve)
    room = min(cap, phys)
    room = room - min(room, staging)
    room = room - min(room, inflight)
  end function
end module
