module wombatvi_texture_prediction
    use, intrinsic :: iso_c_binding
    implicit none

contains

    function texture_predict(n, age, interval, hits, scores) &
        result(status) bind(C, name="wombatvi_texture_predict_v1")

        integer(c_int32_t), value :: n

        integer(c_int32_t), intent(in) :: age(*)
        integer(c_int32_t), intent(in) :: interval(*)
        integer(c_int32_t), intent(in) :: hits(*)

        integer(c_int32_t), intent(out) :: scores(*)

        integer(c_int32_t) :: status
        integer(c_int32_t) :: i, a, t, h
        integer(c_int32_t) :: recent, reuse, due

        status = -1_c_int32_t

        if (n < 0) return

        status = 0_c_int32_t

        do i = 1, n

            a = age(i)
            t = interval(i)
            h = hits(i)

            scores(i) = 0_c_int32_t

            if (a < 0 .or. t < 0 .or. h <= 0) cycle

            recent = max(0_c_int32_t, &
                64_c_int32_t - min(a, 64_c_int32_t)) * 16

            reuse = min(h, 64_c_int32_t) * 32

            due = 0_c_int32_t

            if (h >= 2 .and. t > 0 .and. &
                t <= 4096 .and. a <= 4096) then

                due = max(0_c_int32_t, &
                    16_c_int32_t - abs(t - a)) * 128

            end if

            scores(i) = recent + reuse + due

        end do

    end function texture_predict

end module wombatvi_texture_prediction
