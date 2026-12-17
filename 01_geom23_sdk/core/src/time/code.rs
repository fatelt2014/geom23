// USD 符合性待核：未过契约 §21 三闸
//! 是什么：时间码（时分秒帧）与帧号互转。
//! 参数和返回：TimeCode { hours, minutes, seconds, frames }；to_frame(FrameRate)、from_frame。
//! 一般用法：给用户显示时间位置、输入跳转时用，转换必须显式带帧率。
//! 用在案例：暂无

use core::fmt;

use super::rate::FrameRate;

/// 时间码解析/换算错误。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeCodeError {
    /// 字符串格式不对（分段数、位数、非数字字符）。
    BadFormat,
    /// 帧号超出帧率范围（例如 25fps 下出现 `:30`）。
    FrameOutOfRate,
    /// 数值溢出 `u32` / `u64`。
    OutOfRange,
    /// 帧率为 0，无法换算。
    ZeroRate,
}

impl fmt::Display for TimeCodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            Self::BadFormat => "timecode is not in HH:MM:SS:FF format",
            Self::FrameOutOfRate => "frame number exceeds the frame rate",
            Self::OutOfRange => "timecode value overflows",
            Self::ZeroRate => "frame rate must be non-zero",
        };
        f.write_str(msg)
    }
}

impl std::error::Error for TimeCodeError {}

/// 非丢帧时间码。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TimeCode {
    pub hours: u32,
    pub minutes: u32,
    pub seconds: u32,
    pub frames: u32,
}

impl TimeCode {
    pub const ZERO: Self = Self {
        hours: 0,
        minutes: 0,
        seconds: 0,
        frames: 0,
    };

    pub const fn new(hours: u32, minutes: u32, seconds: u32, frames: u32) -> Self {
        Self {
            hours,
            minutes,
            seconds,
            frames,
        }
    }

    /// 非丢帧时间码使用的**标称帧率**：`29.97 → 30`、`23.976 → 24`（四舍五入）。
    ///
    /// 不能写成 `num / den` 的整数除法：那会把 `30000/1001` 变成 29，
    /// 于是第 30 帧被算成 `00:00:01:01` 而不是 `00:00:01:00`。
    /// 标称帧率是时间码的计数基数，与真实播放速率（`fps()`）是两件事。
    pub fn nominal_fps(rate: FrameRate) -> u64 {
        let num = rate.num() as u64;
        let den = rate.den() as u64;
        if den == 0 || num < den {
            // 不足 1 帧/秒的帧率做不了时间码（`HH:MM:SS:FF` 的 FF 字段会退化），
            // 交给调用方按 `ZeroRate` 处理。
            return 0;
        }
        // 纯整数四舍五入，避免浮点在 `x.5` 处受表示误差影响。
        (num + den / 2) / den
    }

    /// 由绝对帧号换算。帧率取**标称**帧率（`29.97` 按 30 帧/秒计数）。
    pub fn from_frames(frames: u64, rate: FrameRate) -> Result<Self, TimeCodeError> {
        let fps = Self::nominal_fps(rate);
        if fps == 0 {
            return Err(TimeCodeError::ZeroRate);
        }

        let total_seconds = frames / fps;
        let frame_in_second = (frames % fps) as u32;

        let seconds = (total_seconds % 60) as u32;
        let total_minutes = total_seconds / 60;
        let minutes = (total_minutes % 60) as u32;
        let hours = (total_minutes / 60) as u32;

        Ok(Self {
            hours,
            minutes,
            seconds,
            frames: frame_in_second,
        })
    }

    /// 转成绝对帧号。
    pub fn to_frames(self, rate: FrameRate) -> Result<u64, TimeCodeError> {
        let fps = Self::nominal_fps(rate);
        if fps == 0 {
            return Err(TimeCodeError::ZeroRate);
        }
        if self.frames as u64 >= fps {
            return Err(TimeCodeError::FrameOutOfRate);
        }

        let per_minute = 60u64 * fps;
        let total = self.hours as u64 * 60 * per_minute
            + self.minutes as u64 * per_minute
            + self.seconds as u64 * fps
            + self.frames as u64;
        Ok(total)
    }

    /// 解析 `HH:MM:SS:FF` 或 `MM:SS:FF`。
    pub fn parse(text: &str, rate: FrameRate) -> Result<Self, TimeCodeError> {
        let text = text.trim();
        let parts: Vec<&str> = text.split(':').collect();
        if parts.len() < 3 || parts.len() > 4 {
            return Err(TimeCodeError::BadFormat);
        }

        let mut values = [0u32; 4];
        let offset = 4 - parts.len();
        for (i, part) in parts.iter().enumerate() {
            if part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
                return Err(TimeCodeError::BadFormat);
            }
            values[offset + i] = part.parse::<u32>().map_err(|_| TimeCodeError::OutOfRange)?;
        }

        if values[1] >= 60 || values[2] >= 60 {
            return Err(TimeCodeError::BadFormat);
        }

        let tc = Self {
            hours: values[0],
            minutes: values[1],
            seconds: values[2],
            frames: values[3],
        };
        // 校验帧号是否在帧率范围内，并顺带检查能否换算回帧号（溢出保护）。
        tc.to_frames(rate)?;
        Ok(tc)
    }

    /// 一秒有多少帧（标称帧率的整数形式，至少 1）。
    pub fn fps_int(rate: FrameRate) -> u32 {
        Self::nominal_fps(rate).clamp(1, u32::MAX as u64) as u32
    }
}

impl fmt::Display for TimeCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:02}:{:02}:{:02}:{:02}",
            self.hours, self.minutes, self.seconds, self.frames
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_to_timecode() {
        let rate = FrameRate::FPS_25;
        assert_eq!(
            TimeCode::from_frames(0, rate).unwrap(),
            TimeCode::ZERO
        );
        assert_eq!(
            TimeCode::from_frames(25, rate).unwrap(),
            TimeCode::new(0, 0, 1, 0)
        );
        assert_eq!(
            TimeCode::from_frames(25 * 61 + 3, rate).unwrap(),
            TimeCode::new(0, 1, 1, 3)
        );
        assert_eq!(
            TimeCode::from_frames(25 * 3600, rate).unwrap(),
            TimeCode::new(1, 0, 0, 0)
        );
    }

    #[test]
    fn round_trip_through_frames() {
        let rate = FrameRate::FPS_30;
        for frames in [0u64, 1, 29, 30, 1_799, 108_000, 360_000] {
            let tc = TimeCode::from_frames(frames, rate).unwrap();
            assert_eq!(tc.to_frames(rate).unwrap(), frames, "frames {frames}");
        }
    }

    #[test]
    fn non_integer_rate_uses_integer_part() {
        // 29.97 按 30 帧/秒计数（非丢帧时间码）。
        let rate = FrameRate::FPS_29_97;
        let tc = TimeCode::from_frames(30, rate).unwrap();
        assert_eq!(tc, TimeCode::new(0, 0, 1, 0));
        assert_eq!(tc.to_frames(rate).unwrap(), 30);
    }

    #[test]
    fn parse_accepts_both_lengths() {
        let rate = FrameRate::FPS_25;
        assert_eq!(
            TimeCode::parse("01:23:45:12", rate).unwrap(),
            TimeCode::new(1, 23, 45, 12)
        );
        assert_eq!(
            TimeCode::parse("00:00:01:00", rate).unwrap(),
            TimeCode::new(0, 0, 1, 0)
        );
        assert_eq!(
            TimeCode::parse("23:45:12", rate).unwrap(),
            TimeCode::new(0, 23, 45, 12)
        );
        // 前后空白可以接受。
        assert_eq!(
            TimeCode::parse(" 00:00:02:05 ", rate).unwrap(),
            TimeCode::new(0, 0, 2, 5)
        );
    }

    #[test]
    fn parse_rejects_bad_input() {
        let rate = FrameRate::FPS_25;
        assert_eq!(
            TimeCode::parse("01:02", rate),
            Err(TimeCodeError::BadFormat)
        );
        assert_eq!(
            TimeCode::parse("aa:bb:cc:dd", rate),
            Err(TimeCodeError::BadFormat)
        );
        assert_eq!(
            TimeCode::parse("00:00:00:-1", rate),
            Err(TimeCodeError::BadFormat)
        );
        assert_eq!(
            TimeCode::parse("00:61:00:00", rate),
            Err(TimeCodeError::BadFormat)
        );
        // 25fps 下 25 帧非法。
        assert_eq!(
            TimeCode::parse("00:00:00:25", rate),
            Err(TimeCodeError::FrameOutOfRate)
        );
        assert_eq!(
            TimeCode::parse("00:00:00:24", rate).unwrap().frames,
            24
        );
    }

    #[test]
    fn parse_format_round_trip() {
        let rate = FrameRate::FPS_30;
        let text = "02:13:07:19";
        let tc = TimeCode::parse(text, rate).unwrap();
        assert_eq!(tc.to_string(), text);
        let frames = tc.to_frames(rate).unwrap();
        assert_eq!(TimeCode::from_frames(frames, rate).unwrap().to_string(), text);
    }

    #[test]
    fn long_durations_keep_three_digit_hours() {
        let rate = FrameRate::FPS_60;
        let frames = 60u64 * 3600 * 100; // 100 小时
        let tc = TimeCode::from_frames(frames, rate).unwrap();
        assert_eq!(tc.hours, 100);
        assert_eq!(tc.to_string(), "100:00:00:00");
    }

    #[test]
    fn zero_rate_is_an_error_not_a_panic() {
        // FrameRate 构造时禁止 0，所以这里用一个「num < den」的合法帧率验证整数部分为 0 的分支。
        let rate = FrameRate::new(1, 2);
        assert_eq!(
            TimeCode::from_frames(10, rate),
            Err(TimeCodeError::ZeroRate)
        );
        assert_eq!(TimeCode::ZERO.to_frames(rate), Err(TimeCodeError::ZeroRate));
    }
}