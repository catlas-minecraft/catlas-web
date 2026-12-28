//! Connect panel callbacks to the browser app without a dependency from panels to catlas-app.
use super::*;
use gpui::Div;

impl WorkspaceHost for Catlas {
    fn shared(&self) -> &Workspace {
        &self.shared
    }
    fn shared_mut(&mut self) -> &mut Workspace {
        &mut self.shared
    }
    fn layers(&mut self, cx: &mut Context<Self>) {
        Catlas::layers(self, cx)
    }
    fn schedule_draft(&mut self, cx: &mut Context<Self>) {
        Catlas::schedule_draft(self, cx)
    }
}

impl HomeHost for Catlas {
    fn home(&self) -> &home::HomeState {
        &self.home
    }
    fn home_mut(&mut self) -> &mut home::HomeState {
        &mut self.home
    }
    fn create(
        &mut self,
        name: String,
        slug: String,
        tiles: String,
        bluemap_url: String,
        bluemap_map: String,
        cx: &mut Context<Self>,
    ) {
        Catlas::create(self, name, slug, tiles, bluemap_url, bluemap_map, cx)
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        Catlas::refresh(self, cx)
    }
    fn login(&mut self) {
        Catlas::login(self)
    }
    fn navigate(&mut self, url: &str) {
        Catlas::navigate(self, url)
    }
    fn world_url(&self, slug: &str) -> String {
        Catlas::world_url(self, slug)
    }
    fn header_utilities(
        &self,
        primary_signin: bool,
        hide_theme: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        Catlas::header_utilities(self, primary_signin, hide_theme, cx)
    }
}

impl InspectorHost for Catlas {
    fn inspector(&self) -> &inspector::InspectorState {
        &self.inspector
    }
    fn inspector_mut(&mut self) -> &mut inspector::InspectorState {
        &mut self.inspector
    }
    fn changed(&mut self, cx: &mut Context<Self>) {
        Catlas::changed(self, cx)
    }
    fn tag(&mut self, id: Id, k: String, v: String, cx: &mut Context<Self>) {
        Catlas::tag(self, id, k, v, cx)
    }
    fn command(&mut self, key: &str, cx: &mut Context<Self>) {
        Catlas::command(self, key, cx)
    }
    fn set_view_mode(&mut self, mode: ViewMode, cx: &mut Context<Self>) {
        Catlas::set_view_mode(self, mode, cx)
    }
    fn sync_bluemap_overlay(&self, cx: &mut Context<Self>) {
        Catlas::sync_bluemap_overlay(self, cx)
    }
}

impl ReviewHost for Catlas {
    fn review(&self) -> &review::ReviewState {
        &self.review
    }
    fn review_mut(&mut self) -> &mut review::ReviewState {
        &mut self.review
    }
    fn save(&mut self, comment: String, cx: &mut Context<Self>) {
        Catlas::save(self, comment, cx)
    }
}

impl HistoryHost for Catlas {
    fn history(&self) -> &history::History {
        &self.history
    }
    fn history_mut(&mut self) -> &mut history::History {
        &mut self.history
    }
    fn viewport(&mut self, cx: &mut Context<Self>) {
        Catlas::viewport(self, cx)
    }
    fn client() -> catlas_api_client::CatlasApiClient {
        api::client()
    }
}

impl SettingsHost for Catlas {
    fn settings(&self) -> &settings::SettingsState {
        &self.settings
    }
    fn settings_mut(&mut self) -> &mut settings::SettingsState {
        &mut self.settings
    }
    fn copy_text(&mut self, value: &str, cx: &mut Context<Self>) {
        Catlas::copy_text(self, value, cx)
    }
    fn clear_view(slug: Option<&str>) {
        view_url::clear(slug)
    }
    fn flush_inputs(&mut self, cx: &mut Context<Self>) {
        InspectorHost::flush_inspector_drafts(self, cx)
    }
}
