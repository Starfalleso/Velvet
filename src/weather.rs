//! Free, zero-API-key weather dashboard client using Open-Meteo over WinHTTP.

use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;

use anyhow::{anyhow, Result};
use serde::Deserialize;
use windows::core::{w, PCWSTR};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

#[derive(Debug, Clone)]
pub struct HourlyPoint {
    pub label: String,
    pub temp_c: f32,
    pub weather_code: i32,
}

#[derive(Debug, Clone)]
pub struct DailyPoint {
    pub day: String,
    pub weather_code: i32,
    pub precip_prob: u8,
    pub min_c: f32,
    pub max_c: f32,
}

#[derive(Debug, Clone)]
pub struct WeatherData {
    pub city: String,
    pub region: String,
    pub temp_c: f32,
    pub feels_like_c: f32,
    pub humidity: u8,
    pub wind_kmh: f32,
    pub weather_code: i32,
    pub high_c: f32,
    pub low_c: f32,
    pub hourly: Vec<HourlyPoint>,
    pub daily: Vec<DailyPoint>,
}

impl WeatherData {
    pub fn condition_label(code: i32) -> &'static str {
        match code {
            0 => "Clear",
            1 => "Mostly Clear",
            2 => "Partly Cloudy",
            3 => "Overcast",
            45 | 48 => "Foggy",
            51..=57 => "Drizzle",
            61..=65 => "Rain",
            66 | 67 => "Freezing Rain",
            71..=77 => "Snow",
            80..=82 => "Showers",
            85 | 86 => "Snow Showers",
            95..=99 => "Thunderstorm",
            _ => "Cloudy",
        }
    }

    pub fn condition_glyph(code: i32) -> &'static str {
        match code {
            0 | 1 => "\u{2600}",
            2 => "\u{26C5}",
            3 | 45 | 48 => "\u{2601}",
            51..=67 | 80..=82 => "\u{1F327}",
            71..=77 | 85 | 86 => "\u{2744}",
            95..=99 => "\u{26A1}",
            _ => "\u{2601}",
        }
    }
}

struct WinHttpHandle(*mut c_void);

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn http_get_string(host: &str, path: &str) -> Result<String> {
    let host_w = to_wide_null(host);
    let path_w = to_wide_null(path);

    let session = WinHttpHandle(unsafe {
        WinHttpOpen(
            w!("Velvet/0.1"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    });
    if session.0.is_null() {
        return Err(anyhow!("WinHttpOpen failed"));
    }

    let connect = WinHttpHandle(unsafe { WinHttpConnect(session.0, PCWSTR(host_w.as_ptr()), 443, 0) });
    if connect.0.is_null() {
        return Err(anyhow!("WinHttpConnect failed"));
    }

    let request = WinHttpHandle(unsafe {
        WinHttpOpenRequest(
            connect.0,
            w!("GET"),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    });
    if request.0.is_null() {
        return Err(anyhow!("WinHttpOpenRequest failed"));
    }

    unsafe {
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)
            .map_err(|e| anyhow!("Weather request failed: {e}"))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())
            .map_err(|e| anyhow!("Weather response failed: {e}"))?;

        let mut status = 0u32;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .map_err(|e| anyhow!("Weather header query failed: {e}"))?;
        if status >= 400 {
            return Err(anyhow!("Weather API returned HTTP {status}"));
        }

        let mut body = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let mut read = 0u32;
            WinHttpReadData(
                request.0,
                chunk.as_mut_ptr() as *mut c_void,
                chunk.len() as u32,
                &mut read,
            )
            .map_err(|e| anyhow!("Weather read failed: {e}"))?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read as usize]);
            if body.len() > 2 * 1024 * 1024 {
                break;
            }
        }

        Ok(String::from_utf8_lossy(&body).into_owned())
    }
}

#[derive(Deserialize)]
struct GeoResponse {
    results: Option<Vec<GeoResult>>,
}

#[derive(Deserialize)]
struct GeoResult {
    name: String,
    #[serde(default)]
    admin1: String,
    #[serde(default)]
    country_code: String,
    latitude: f64,
    longitude: f64,
}

#[derive(Deserialize)]
struct ForecastResponse {
    current: ForecastCurrent,
    hourly: ForecastHourly,
    daily: ForecastDaily,
}

#[derive(Deserialize)]
struct ForecastCurrent {
    #[serde(default)]
    time: String,
    temperature_2m: f32,
    apparent_temperature: f32,
    relative_humidity_2m: f32,
    wind_speed_10m: f32,
    weather_code: i32,
}

#[derive(Deserialize)]
struct ForecastHourly {
    time: Vec<String>,
    temperature_2m: Vec<f32>,
    weather_code: Vec<i32>,
}

#[derive(Deserialize)]
struct ForecastDaily {
    time: Vec<String>,
    weather_code: Vec<i32>,
    temperature_2m_max: Vec<f32>,
    temperature_2m_min: Vec<f32>,
    #[serde(default)]
    precipitation_probability_max: Vec<Option<f32>>,
}

#[derive(Debug, Default, Clone)]
pub struct YasbWeatherDefaults {
    pub api_key: Option<String>,
    pub location: Option<String>,
    pub is_fahrenheit: Option<bool>,
}

/// Reads WeatherAPI settings from `~/.config/yasb/config.yaml` at runtime without
/// bundling or hardcoding any user credentials.
pub fn read_yasb_weather_config() -> YasbWeatherDefaults {
    let mut out = YasbWeatherDefaults::default();
    let Some(home) = dirs::home_dir() else {
        return out;
    };
    let path = home.join(".config").join("yasb").join("config.yaml");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return out;
    };

    let mut in_weather_block = false;
    let mut weather_indent = 0usize;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();

        if !in_weather_block {
            if trimmed == "weather:" {
                in_weather_block = true;
                weather_indent = indent;
            }
            continue;
        }

        if indent <= weather_indent {
            break;
        }

        if let Some((key, val)) = trimmed.split_once(':') {
            let v = val.trim().trim_matches('"').trim_matches('\'').trim();
            if v.is_empty() || v == "$env:YASB_WEATHER_API_KEY" {
                continue;
            }
            match key.trim() {
                "api_key" => out.api_key = Some(v.to_string()),
                "location" => out.location = Some(v.to_string()),
                "units" => {
                    if v.eq_ignore_ascii_case("imperial") {
                        out.is_fahrenheit = Some(true);
                    } else if v.eq_ignore_ascii_case("metric") {
                        out.is_fahrenheit = Some(false);
                    }
                }
                _ => {}
            }
        }
    }

    out
}

pub fn effective_default_city(configured_city: &str) -> String {
    let trimmed = configured_city.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    if let Some(loc) = read_yasb_weather_config().location {
        return loc;
    }
    "San Francisco".to_string()
}

pub fn fetch_weather(city_query: &str, config_api_key: &str) -> Result<WeatherData> {
    let yasb = read_yasb_weather_config();
    let api_key = if !config_api_key.trim().is_empty() {
        Some(config_api_key.trim().to_string())
    } else {
        yasb.api_key
    };

    let q = {
        let t = city_query.trim();
        if !t.is_empty() {
            t.to_string()
        } else if let Some(loc) = yasb.location {
            loc
        } else {
            return Err(anyhow!("Enter a city name"));
        }
    };

    if let Some(key) = api_key {
        if let Ok(data) = fetch_weatherapi(&key, &q) {
            return Ok(data);
        }
    }

    fetch_open_meteo(&q)
}

#[derive(Deserialize)]
struct WaResponse {
    location: WaLocation,
    current: WaCurrent,
    forecast: WaForecast,
}

#[derive(Deserialize)]
struct WaLocation {
    name: String,
    #[serde(default)]
    region: String,
    #[serde(default)]
    country: String,
    #[serde(default)]
    localtime: String,
}

#[derive(Deserialize)]
struct WaCondition {
    text: String,
    code: i32,
}

#[derive(Deserialize)]
struct WaCurrent {
    temp_c: f32,
    feelslike_c: f32,
    humidity: f32,
    wind_kph: f32,
    condition: WaCondition,
}

#[derive(Deserialize)]
struct WaForecast {
    forecastday: Vec<WaForecastDay>,
}

#[derive(Deserialize)]
struct WaForecastDay {
    date: String,
    day: WaDay,
    hour: Vec<WaHour>,
}

#[derive(Deserialize)]
struct WaDay {
    maxtemp_c: f32,
    mintemp_c: f32,
    #[serde(default)]
    daily_chance_of_rain: f32,
    condition: WaCondition,
}

#[derive(Deserialize)]
struct WaHour {
    time: String,
    temp_c: f32,
    condition: WaCondition,
}

fn map_weatherapi_code_to_wmo(code: i32) -> i32 {
    match code {
        1000 => 0,
        1003 => 2,
        1006 | 1009 => 3,
        1030 | 1135 | 1147 => 45,
        1063 | 1150 | 1153 | 1180 | 1183 | 1240 => 53,
        1186 | 1189 | 1192 | 1195 | 1243 | 1246 => 63,
        1066 | 1114 | 1117 | 1210..=1225 | 1255 | 1258 => 73,
        1087 | 1273 | 1276 | 1279 | 1282 => 95,
        _ => 2,
    }
}

fn fetch_weatherapi(api_key: &str, city_query: &str) -> Result<WeatherData> {
    let path = format!(
        "/v1/forecast.json?key={}&q={}&days=5&aqi=no&alerts=no",
        url_encode(api_key),
        url_encode(city_query)
    );
    let raw = http_get_string("api.weatherapi.com", &path)?;
    let wa: WaResponse = serde_json::from_str(&raw)?;

    let first_day = wa.forecast.forecastday.first();
    let high_c = first_day.map(|d| d.day.maxtemp_c).unwrap_or(wa.current.temp_c);
    let low_c = first_day.map(|d| d.day.mintemp_c).unwrap_or(wa.current.temp_c);

    // Flatten hours across forecast days and align with location.localtime hour
    let all_hours: Vec<&WaHour> = wa
        .forecast
        .forecastday
        .iter()
        .flat_map(|d| d.hour.iter())
        .collect();
    let cur_hour_key = wa.location.localtime.get(..13).unwrap_or("");
    let start = if !cur_hour_key.is_empty() {
        all_hours
            .iter()
            .position(|h| h.time.starts_with(cur_hour_key))
            .unwrap_or(0)
    } else {
        0
    };

    let mut hourly = Vec::new();
    for offset in 0..8 {
        let Some(h) = all_hours.get(start + offset) else {
            break;
        };
        if offset == 0 {
            hourly.push(HourlyPoint {
                label: "Now".to_string(),
                temp_c: wa.current.temp_c,
                weather_code: map_weatherapi_code_to_wmo(wa.current.condition.code),
            });
        } else {
            let label = h
                .time
                .split(' ')
                .nth(1)
                .map(|t| t[..2.min(t.len())].to_string() + "h")
                .unwrap_or_default();
            hourly.push(HourlyPoint {
                label,
                temp_c: h.temp_c,
                weather_code: map_weatherapi_code_to_wmo(h.condition.code),
            });
        }
    }

    let daily: Vec<DailyPoint> = wa
        .forecast
        .forecastday
        .iter()
        .enumerate()
        .take(5)
        .map(|(idx, d)| {
            let day = if idx == 0 {
                "Today".to_string()
            } else {
                d.date.split('-').skip(1).collect::<Vec<_>>().join("/")
            };
            DailyPoint {
                day,
                weather_code: map_weatherapi_code_to_wmo(d.day.condition.code),
                precip_prob: d.day.daily_chance_of_rain.clamp(0.0, 100.0) as u8,
                min_c: d.day.mintemp_c,
                max_c: d.day.maxtemp_c,
            }
        })
        .collect();

    let region = if !wa.location.region.is_empty() {
        format!("{}, {}", wa.location.region, wa.location.country)
    } else {
        wa.location.country
    };

    let _ = &wa.current.condition.text;

    Ok(WeatherData {
        city: wa.location.name,
        region,
        temp_c: wa.current.temp_c,
        feels_like_c: wa.current.feelslike_c,
        humidity: wa.current.humidity.clamp(0.0, 100.0) as u8,
        wind_kmh: wa.current.wind_kph,
        weather_code: map_weatherapi_code_to_wmo(wa.current.condition.code),
        high_c,
        low_c,
        hourly,
        daily,
    })
}

fn fetch_open_meteo(city_query: &str) -> Result<WeatherData> {
    let q = city_query.trim();
    if q.is_empty() {
        return Err(anyhow!("Enter a city name"));
    }

    // Open-Meteo geocoding works best with just the city name (strip trailing ", State/Country").
    let search_name = q.split(',').next().unwrap_or(q).trim();
    let geo_path = format!(
        "/v1/search?name={}&count=1&language=en&format=json",
        url_encode(search_name)
    );
    let geo_raw = http_get_string("geocoding-api.open-meteo.com", &geo_path)?;
    let geo: GeoResponse = serde_json::from_str(&geo_raw)?;
    let place = geo
        .results
        .and_then(|mut r| r.drain(..).next())
        .ok_or_else(|| anyhow!("City not found: {q}"))?;

    let fc_path = format!(
        "/v1/forecast?latitude={:.4}&longitude={:.4}&current=temperature_2m,relative_humidity_2m,apparent_temperature,wind_speed_10m,weather_code&hourly=temperature_2m,weather_code&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max&forecast_days=5&timezone=auto",
        place.latitude, place.longitude
    );
    let fc_raw = http_get_string("api.open-meteo.com", &fc_path)?;
    let fc: ForecastResponse = serde_json::from_str(&fc_raw)?;

    let high_c = fc.daily.temperature_2m_max.first().copied().unwrap_or(fc.current.temperature_2m);
    let low_c = fc.daily.temperature_2m_min.first().copied().unwrap_or(fc.current.temperature_2m);

    // Align the 8-hour strip with `fc.current.time` (e.g. "2026-12-30T18:45" -> "2026-12-30T18")
    let cur_hour_prefix = fc.current.time.get(..13).unwrap_or("");
    let start = if !cur_hour_prefix.is_empty() {
        fc.hourly
            .time
            .iter()
            .position(|t| t.starts_with(cur_hour_prefix))
            .unwrap_or(0)
    } else {
        0
    };

    let mut hourly = Vec::new();
    for offset in 0..8 {
        let idx = start + offset;
        if idx >= fc.hourly.time.len() {
            break;
        }
        if offset == 0 {
            hourly.push(HourlyPoint {
                label: "Now".to_string(),
                temp_c: fc.current.temperature_2m,
                weather_code: fc.current.weather_code,
            });
        } else {
            let label = fc.hourly.time[idx]
                .split('T')
                .nth(1)
                .map(|t| t[..2.min(t.len())].to_string() + "h")
                .unwrap_or_default();
            hourly.push(HourlyPoint {
                label,
                temp_c: fc.hourly.temperature_2m.get(idx).copied().unwrap_or(0.0),
                weather_code: fc.hourly.weather_code.get(idx).copied().unwrap_or(0),
            });
        }
    }

    let day_names = ["Today", "Day 2", "Day 3", "Day 4", "Day 5"];
    let mut daily = Vec::new();
    for idx in 0..fc.daily.time.len().min(5) {
        let day = if idx == 0 {
            "Today".to_string()
        } else {
            fc.daily.time[idx]
                .split('-')
                .skip(1)
                .collect::<Vec<_>>()
                .join("/")
                .if_empty(day_names.get(idx).copied().unwrap_or("Next"))
        };
        let precip = fc
            .daily
            .precipitation_probability_max
            .get(idx)
            .and_then(|v| *v)
            .unwrap_or(0.0)
            .clamp(0.0, 100.0) as u8;
        daily.push(DailyPoint {
            day,
            weather_code: fc.daily.weather_code.get(idx).copied().unwrap_or(0),
            precip_prob: precip,
            min_c: fc.daily.temperature_2m_min.get(idx).copied().unwrap_or(0.0),
            max_c: fc.daily.temperature_2m_max.get(idx).copied().unwrap_or(0.0),
        });
    }

    let region = if !place.admin1.is_empty() {
        format!("{}, {}", place.admin1, place.country_code)
    } else {
        place.country_code
    };

    Ok(WeatherData {
        city: place.name,
        region,
        temp_c: fc.current.temperature_2m,
        feels_like_c: fc.current.apparent_temperature,
        humidity: fc.current.relative_humidity_2m.clamp(0.0, 100.0) as u8,
        wind_kmh: fc.current.wind_speed_10m,
        weather_code: fc.current.weather_code,
        high_c,
        low_c,
        hourly,
        daily,
    })
}

trait StrFallback {
    fn if_empty(self, fallback: &str) -> String;
}

impl StrFallback for String {
    fn if_empty(self, fallback: &str) -> String {
        if self.is_empty() {
            fallback.to_string()
        } else {
            self
        }
    }
}
