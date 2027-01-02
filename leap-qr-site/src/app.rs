use crate::pages::{HomePage, LeapConfigPage, WifiPage};
use yew::prelude::*;
use yew_router::prelude::*;

#[derive(Clone, PartialEq, Routable)]
pub enum Route {
    #[at("/")]
    Home,
    #[at("/wifi")]
    Wifi,
    #[at("/leap")]
    Leap,
    #[not_found]
    #[at("/404")]
    NotFound,
}

fn switch(route: Route) -> Html {
    match route {
        Route::Home => html! { <HomePage /> },
        Route::Wifi => html! { <WifiPage /> },
        Route::Leap => html! { <LeapConfigPage /> },
        Route::NotFound => html! { <Redirect<Route> to={Route::Home} /> },
    }
}

#[function_component(App)]
pub fn app() -> Html {
    html! {
        <BrowserRouter>
            <div class="page">
                <main><Switch<Route> render={switch} /></main>
                <footer>
                    <strong>{"Keep your QR codes private."}</strong>
                    {" They contain your credentials. Settings stay in this browser and are never sent to a server or saved by this app."}
                </footer>
            </div>
        </BrowserRouter>
    }
}
