use beatseam_api::mutations::MutationsResponseDto;
use laravel::http::{Created, Request};

use crate::auth::middleware::principal;
use crate::http::validate;

pub async fn apply(request: Request) -> laravel::Result<Created<MutationsResponseDto>> {
    let actor = principal(&request)?;
    let mutations = validate::parse_mutations_request(&request)?;
    let results = crate::userdata::service::apply_mutations(&actor.user.id, mutations).await?;
    Ok(Created(MutationsResponseDto { results }))
}
