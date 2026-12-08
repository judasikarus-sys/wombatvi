! SPDX-License-Identifier: AGPL-3.0-or-later
module fox_texture_priority
  use iso_c_binding
  implicit none
contains
  subroutine priority(n, flags, age, demand, bytes, score) bind(C, name="fox_texture_priority_f90")
    integer(c_int32_t), value :: n
    integer(c_int32_t), intent(in) :: flags(n), age(n), demand(n)
    integer(c_int64_t), intent(in) :: bytes(n)
    integer(c_int32_t), intent(out) :: score(n)
    integer(c_int32_t) :: i, a, d, cost, p
    ! Bounded arithmetic; visible class dominates all background scores.
    do i=1,n
      a = min(max(age(i),0_c_int32_t),65535_c_int32_t)
      d = min(max(demand(i),0_c_int32_t),65535_c_int32_t)
      cost = int(min(ishft(bytes(i),-12),65535_c_int64_t),c_int32_t)
      p = a*16 + d*4 + 65535 - cost
      if (btest(flags(i),0)) p = p + 2000000_c_int32_t
      score(i) = merge(p,-1_c_int32_t,iand(flags(i),14_c_int32_t)==14 .and. bytes(i)>0)
    end do
  end subroutine
end module
