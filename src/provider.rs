use laravel::foundation::ServiceProvider;
use spatie_package_tools::Package;

use crate::{Analytics, Config};

/// Register environment-backed configuration and a lazy shared [`Analytics`] client.
///
/// Registration and application boot do not read credentials or contact Google.
/// Resolve the client inside an application scope to load credentials from storage.
/// Application configuration and service bindings can override the package defaults.
pub fn service_provider() -> impl ServiceProvider {
    Package::<Config>::new("analytics")
        .config(|config, env| {
            config.set(Config::from_env(env));
        })
        .register(|services| {
            services.singleton(|app| async move {
                Ok(Analytics::from_config(app.config().section::<Config>().clone()).await?)
            });
        })
}
