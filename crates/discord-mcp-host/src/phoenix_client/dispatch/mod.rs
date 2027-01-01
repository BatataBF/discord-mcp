mod rest_parity;
mod rpc;
mod user_client;

use serde_json::Value;

use super::PhoenixDispatch;

pub fn dispatch(name: &str, args: &Value) -> Option<Result<PhoenixDispatch, String>> {
    rpc::dispatch_rpc(name, args)
        .or_else(|| rest_parity::dispatch_rest_parity(name, args))
        .or_else(|| user_client::dispatch_user_client(name, args))
}
