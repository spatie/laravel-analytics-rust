use std::time::Duration;

use serde::{Serialize, de::DeserializeOwned};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::query::Range;
use crate::report::{Response, Row};
use crate::{Analytics, Error, Query};

impl Analytics {
    pub(crate) async fn fetch_request<T: Serialize + DeserializeOwned>(
        &self,
        range: Range,
        query: &Query,
        decode: impl Fn(Row) -> Result<T, Error>,
    ) -> Result<Vec<T>, Error> {
        let mut request = query.request(range)?;
        let realtime = matches!(range, Range::Minutes(_));
        let operation = if realtime {
            "runRealtimeReport"
        } else {
            "runReport"
        };
        let key = format!(
            "spatie.analytics.v2.{:x}",
            Sha256::digest(serde_json::to_vec(&(
                &self.identity,
                self.config.endpoint.as_str(),
                &self.config.property_id,
                operation,
                std::any::type_name::<T>(),
                &request,
            ))?)
        );
        if let Some((cache, _)) = &self.cache
            && let Some(value) = cache.get(&key).await.map_err(Error::Cache)?
        {
            return Ok(value);
        }
        let url = self
            .config
            .endpoint
            .join(&format!(
                "v1beta/properties/{}:{operation}",
                self.config.property_id
            ))
            .map_err(|_| Error::Configuration("invalid report endpoint".into()))?;
        let mut result = Vec::new();
        let mut next_offset = query.offset;
        loop {
            // Realtime has no offset support, so request the full caller limit once.
            let limit = if realtime {
                query.max_results
            } else {
                (query.max_results - result.len() as u32).min(self.config.page_size)
            };
            if !realtime {
                request["offset"] = json!(next_offset.to_string());
            }
            request["limit"] = json!(limit.to_string());
            let token = self.auth.token(&self.http).await?;
            let response = self
                .http
                .post(url.clone())
                .bearer_auth(&token)
                .json(&request)
                .send()
                .await
                .map_err(Error::Transport)?;
            let status = response.status();
            let retry_after = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse().ok())
                .map(Duration::from_secs);
            let body = response.bytes().await.map_err(Error::Transport)?;
            if !status.is_success() {
                let error: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                return Err(Error::Api {
                    status: status.as_u16(),
                    code: error["error"]["status"].as_str().unwrap_or_default().into(),
                    message: error["error"]["message"]
                        .as_str()
                        .unwrap_or("non-JSON or unrecognized API error")
                        .into(),
                    retry_after,
                });
            }
            let page: Response = serde_json::from_slice(&body)?;
            if page
                .dimension_headers
                .iter()
                .map(|h| &h.name)
                .ne(query.dimensions.iter())
                || page
                    .metric_headers
                    .iter()
                    .map(|h| &h.name)
                    .ne(query.metrics.iter())
                || page.rows.iter().any(|r| {
                    r.dimension_values.len() != query.dimensions.len()
                        || r.metric_values.len() != query.metrics.len()
                })
                || page.rows.len() > limit as usize
                || (!page.rows.is_empty() && next_offset + page.rows.len() as u64 > page.row_count)
            {
                return Err(Error::InvalidReport(
                    "columns, row sizes, or rowCount do not match the request".into(),
                ));
            }
            if page.rows.is_empty() && next_offset < page.row_count {
                return Err(Error::InvalidReport(
                    "pagination made no progress before rowCount".into(),
                ));
            }
            next_offset += page.rows.len() as u64;
            for row in page.rows {
                result.push(decode(row)?);
            }
            if realtime
                || result.len() == query.max_results as usize
                || next_offset >= page.row_count
            {
                break;
            }
        }
        if let Some((cache, ttl)) = &self.cache {
            cache.put(&key, &result, *ttl).await.map_err(Error::Cache)?;
        }
        Ok(result)
    }
}
