//! GET /api/map: seed geometry for the SVG map (cacheable for an hour).

use axum::extract::State;
use axum::http::{header, HeaderValue};
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::AppState;
use crate::domain::geo;
use crate::error::AppResult;
use crate::http::auth::CurrentUser;
use crate::model::{MapData, MapDistrict, MapPark, MapProjection, MapRoad};
use crate::store;

pub async fn get_map(State(st): State<AppState>, _me: CurrentUser) -> AppResult<Response> {
    let districts = store::map::districts(&st.pool).await?;
    let features = store::map::features(&st.pool).await?;
    let mut coast = serde_json::Value::Array(vec![]);
    let mut water_label = serde_json::json!([geo::WIDTH_M - 1000, geo::HEIGHT_M - 600]);
    let (mut roads, mut parks) = (vec![], vec![]);
    for f in features {
        match f.kind.as_str() {
            "coast" => coast = f.geometry,
            "water_label" => water_label = f.geometry,
            "road" => roads.push(MapRoad { id: f.id, name: f.name, class: f.class.unwrap_or_else(|| "minor".into()), line: f.geometry }),
            "park" => parks.push(MapPark { id: f.id, name: f.name.unwrap_or_default(), polygon: f.geometry }),
            _ => {}
        }
    }
    let body = MapData {
        city: geo::CITY.into(),
        width_m: geo::WIDTH_M,
        height_m: geo::HEIGHT_M,
        projection: MapProjection {
            origin_lat: geo::ORIGIN_LAT,
            origin_lon: geo::ORIGIN_LON,
            m_per_deg_lat: geo::M_PER_DEG_LAT,
            m_per_deg_lon: geo::M_PER_DEG_LON,
        },
        coast,
        districts: districts
            .into_iter()
            .map(|d| MapDistrict { id: d.id, name: d.name, polygon: d.polygon, label: [i64::from(d.label_x), i64::from(d.label_y)] })
            .collect(),
        roads,
        parks,
        water_label,
    };
    let mut res = Json(body).into_response();
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=3600"));
    Ok(res)
}
