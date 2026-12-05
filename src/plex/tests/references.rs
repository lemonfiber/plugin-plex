use lemonfiber_fixtures::http::{Answer, Fake};
use lemonfiber_ports::service::{EpisodeNumbers, Medium, Screening as _};

use super::{plex, Shared};

/// `GET /library/metadata/4` as the pinned Plex Media Server 1.43.4.10903 answered it for the
/// episode Firefly S01E02, whose own `tvdb://` is the episode's and not its series':
/// `docker.io/plexinc/pms-docker@sha256:e0ab27395614a8e1a4fdf84c6bc60ac664915cfdde70c52d030c7728a1c48e14`.
/// Each recording here keeps the fields this adapter reads, as that server answered them.
const EPISODE: &str = include_str!("recorded/episode.json");

/// `GET /library/metadata/2` of that Plex for the series Firefly.
const SERIES: &str = include_str!("recorded/series.json");

/// `GET /library/metadata/1` of that Plex for the film Sintel, which carries a `tvdb://` too.
const FILM: &str = include_str!("recorded/film.json");

/// `GET /library/sections/1/all?includeGuids=1` of that Plex, holding Sintel.
const FILMS: &str = include_str!("recorded/films.json");

/// `GET /library/sections/2/all?includeGuids=1` of that Plex, holding Firefly.
const SHOWS: &str = include_str!("recorded/shows.json");

/// `GET /library/sections/1/all` of that Plex: without `includeGuids` it lists no `Guid`.
const FILMS_WITHOUT_GUIDS: &str = include_str!("recorded/films-without-guids.json");

#[tokio::test]
async fn holdings_answer_a_film_by_its_tmdb_id_and_a_series_by_its_tvdb_id() {
    let shared = Shared::claimed("references-held");
    let read = |listed: &'static str| {
        let fake = Fake::by_path(vec![("/library/all", Answer::reply(200, listed))]);
        let plex = plex(&fake, &shared);
        async move {
            plex.holdings(None, 5).await.ok().map(|all| {
                all.into_iter()
                    .map(|one| (one.medium, one.reference, one.episode))
                    .collect::<Vec<_>>()
            })
        }
    };
    assert_eq!(
        read(FILMS).await,
        Some(vec![(Medium::Film, Some(45_745), None)])
    );
    assert_eq!(
        read(SHOWS).await,
        Some(vec![(Medium::Series, Some(78_874), None)])
    );
    assert_eq!(
        read(FILMS_WITHOUT_GUIDS).await,
        Some(vec![(Medium::Film, None, None)])
    );
}

#[tokio::test]
async fn an_episode_is_answered_by_its_series_tvdb_id_and_its_numbers() {
    let shared = Shared::claimed("references-episode");
    let fake = Fake::by_path(vec![
        ("/library/metadata/4", Answer::reply(200, EPISODE)),
        ("/library/metadata/2", Answer::reply(200, SERIES)),
    ]);
    let title = plex(&fake, &shared).title(None, "4").await;
    let read = title
        .ok()
        .flatten()
        .map(|title| (title.item.medium, title.item.reference, title.item.episode));
    assert_eq!(
        read,
        Some((
            Medium::Episode,
            Some(78_874),
            Some(EpisodeNumbers {
                season: 1,
                number: 2
            })
        ))
    );
}

#[tokio::test]
async fn an_episode_whose_series_is_absent_or_a_film_answers_no_reference() {
    let shared = Shared::claimed("references-orphan");
    for series in [
        Answer::reply(404, ""),
        Answer::reply(
            200,
            FILM.replace(r#""ratingKey": "1""#, r#""ratingKey": "2""#),
        ),
    ] {
        let fake = Fake::by_path(vec![
            ("/library/metadata/4", Answer::reply(200, EPISODE)),
            ("/library/metadata/2", series),
        ]);
        let title = plex(&fake, &shared).title(None, "4").await;
        let read = title
            .ok()
            .flatten()
            .map(|title| (title.item.reference, title.item.episode.is_some()));
        assert_eq!(read, Some((None, true)));
    }
}

#[tokio::test]
async fn an_episode_naming_no_series_answers_no_reference() {
    let shared = Shared::claimed("references-parentless");
    let parentless = EPISODE.replace("grandparentRatingKey", "elsewhere");
    let fake = Fake::by_path(vec![(
        "/library/metadata/4",
        Answer::reply(200, parentless),
    )]);
    let title = plex(&fake, &shared).title(None, "4").await;
    assert_eq!(
        title.ok().flatten().map(|title| title.item.reference),
        Some(None)
    );
}

#[tokio::test]
async fn a_film_title_is_answered_by_its_tmdb_id_and_never_its_tvdb_id() {
    let shared = Shared::claimed("references-film");
    let fake = Fake::by_path(vec![("/library/metadata/1", Answer::reply(200, FILM))]);
    let title = plex(&fake, &shared).title(None, "1").await;
    let read = title
        .ok()
        .flatten()
        .map(|title| (title.item.medium, title.item.reference, title.item.episode));
    assert_eq!(read, Some((Medium::Film, Some(45_745), None)));
}

#[tokio::test]
async fn a_series_title_lends_its_tvdb_id_and_season_to_each_of_its_episodes() {
    let shared = Shared::claimed("references-series");
    let seasons = r#"{"MediaContainer":{"size":1,"Metadata":[{"ratingKey":"3","type":"season","title":"Season 1","index":1}]}}"#;
    let episodes = r#"{"MediaContainer":{"size":1,"Metadata":[{"ratingKey":"4","type":"episode","title":"Bushwhacked","index":2}]}}"#;
    let fake = Fake::by_path(vec![
        ("/library/metadata/2/children", Answer::reply(200, seasons)),
        ("/library/metadata/3/children", Answer::reply(200, episodes)),
        ("/library/metadata/2", Answer::reply(200, SERIES)),
    ]);
    let title = plex(&fake, &shared).title(None, "2").await.ok().flatten();
    assert_eq!(
        title
            .as_ref()
            .map(|title| (title.item.reference, title.item.episode)),
        Some((Some(78_874), None))
    );
    let held: Vec<_> = title
        .into_iter()
        .flat_map(|title| title.seasons)
        .flat_map(|season| season.episodes)
        .map(|episode| (episode.number, episode.item.reference, episode.item.episode))
        .collect();
    assert_eq!(
        held,
        vec![(
            Some(2),
            Some(78_874),
            Some(EpisodeNumbers {
                season: 1,
                number: 2
            })
        )]
    );
}
