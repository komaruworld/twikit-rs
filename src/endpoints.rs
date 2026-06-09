//! Twitter/X web API endpoint constants.
#![allow(missing_docs)]

use crate::constants::DOMAIN;

/// GraphQL endpoint path with operation id and name.
#[derive(Debug, Clone, Copy)]
pub struct GqlEndpoint {
    /// Query id.
    pub query_id: &'static str,
    /// Operation name.
    pub operation: &'static str,
}

impl GqlEndpoint {
    /// Build the absolute URL.
    pub fn url(self) -> String {
        match self.operation {
            "UserByScreenName" => {
                format!(
                    "https://api.twitter.com/graphql/{}/{}",
                    self.query_id, self.operation
                )
            }
            _ => {
                format!(
                    "https://{DOMAIN}/i/api/graphql/{}/{}",
                    self.query_id, self.operation
                )
            }
        }
    }
}

pub const SEARCH_TIMELINE: GqlEndpoint = GqlEndpoint {
    query_id: "mjP9fB_MpScfXblKwpTDBg",
    operation: "SearchTimeline",
};
pub const SEARCH_TIMELINE_ALT: GqlEndpoint = GqlEndpoint {
    query_id: "flaR-PUMshxFWZWPNpq4zA",
    operation: "SearchTimeline",
};
pub const SIMILAR_POSTS: GqlEndpoint = GqlEndpoint {
    query_id: "EToazR74i0rJyZYalfVEAQ",
    operation: "SimilarPosts",
};
pub const CREATE_NOTE_TWEET: GqlEndpoint = GqlEndpoint {
    query_id: "ByrXQo8QMEZTYkChIrGdZg",
    operation: "CreateNoteTweet",
};
pub const CREATE_TWEET: GqlEndpoint = GqlEndpoint {
    query_id: "zWBsbUW6mqkNJv25Yrp-_Q",
    operation: "CreateTweet",
};
pub const CREATE_SCHEDULED_TWEET: GqlEndpoint = GqlEndpoint {
    query_id: "LCVzRQGxOaGnOnYH01NQXg",
    operation: "CreateScheduledTweet",
};
pub const DELETE_TWEET: GqlEndpoint = GqlEndpoint {
    query_id: "nxpZCY2K-I6QoFHAHeojFQ",
    operation: "DeleteTweet",
};
pub const USER_BY_SCREEN_NAME: GqlEndpoint = GqlEndpoint {
    query_id: "681MIj51w00Aj6dY0GXnHw",
    operation: "UserByScreenName",
};
pub const USER_BY_REST_ID: GqlEndpoint = GqlEndpoint {
    query_id: "tD8zKvQzwY3kdx5yz6YmOw",
    operation: "UserByRestId",
};
pub const TWEET_DETAIL: GqlEndpoint = GqlEndpoint {
    query_id: "U0HTv-bAWTBYylwEMT7x5A",
    operation: "TweetDetail",
};
pub const TWEET_RESULT_BY_REST_ID: GqlEndpoint = GqlEndpoint {
    query_id: "Xl5pC_lBk_gcO2ItU39DQw",
    operation: "TweetResultByRestId",
};
pub const TWEET_RESULTS_BY_REST_IDS: GqlEndpoint = GqlEndpoint {
    query_id: "PTN9HhBAlpoCTHfspDgqLA",
    operation: "TweetResultsByRestIds",
};
pub const FETCH_SCHEDULED_TWEETS: GqlEndpoint = GqlEndpoint {
    query_id: "ITtjAzvlZni2wWXwf295Qg",
    operation: "FetchScheduledTweets",
};
pub const DELETE_SCHEDULED_TWEET: GqlEndpoint = GqlEndpoint {
    query_id: "CTOVqej0JBXAZSwkp1US0g",
    operation: "DeleteScheduledTweet",
};
pub const RETWEETERS: GqlEndpoint = GqlEndpoint {
    query_id: "X-XEqG5qHQSAwmvy00xfyQ",
    operation: "Retweeters",
};
pub const FAVORITERS: GqlEndpoint = GqlEndpoint {
    query_id: "LLkw5EcVutJL6y-2gkz22A",
    operation: "Favoriters",
};
pub const FETCH_COMMUNITY_NOTE: GqlEndpoint = GqlEndpoint {
    query_id: "fKWPPj271aTM-AB9Xp48IA",
    operation: "BirdwatchFetchOneNote",
};
pub const USER_TWEETS: GqlEndpoint = GqlEndpoint {
    query_id: "QWF3SzpHmykQHsQMixG0cg",
    operation: "UserTweets",
};
pub const USER_TWEETS_AND_REPLIES: GqlEndpoint = GqlEndpoint {
    query_id: "vMkJyzx1wdmvOeeNG0n6Wg",
    operation: "UserTweetsAndReplies",
};
pub const USER_MEDIA: GqlEndpoint = GqlEndpoint {
    query_id: "2tLOJWwGuCTytDrGBg8VwQ",
    operation: "UserMedia",
};
pub const USER_LIKES: GqlEndpoint = GqlEndpoint {
    query_id: "IohM3gxQHfvWePH5E3KuNA",
    operation: "Likes",
};
pub const USER_HIGHLIGHTS_TWEETS: GqlEndpoint = GqlEndpoint {
    query_id: "tHFm_XZc_NNi-CfUThwbNw",
    operation: "UserHighlightsTweets",
};
pub const HOME_TIMELINE: GqlEndpoint = GqlEndpoint {
    query_id: "-X_hcgQzmHGl29-UXxz4sw",
    operation: "HomeTimeline",
};
pub const HOME_LATEST_TIMELINE: GqlEndpoint = GqlEndpoint {
    query_id: "U0cdisy7QFIoTfu3-Okw0A",
    operation: "HomeLatestTimeline",
};
pub const FAVORITE_TWEET: GqlEndpoint = GqlEndpoint {
    query_id: "lI07N6Otwv1PhnEgXILM7A",
    operation: "FavoriteTweet",
};
pub const UNFAVORITE_TWEET: GqlEndpoint = GqlEndpoint {
    query_id: "ZYKSe-w7KEslx3JhSIk5LA",
    operation: "UnfavoriteTweet",
};
pub const CREATE_RETWEET: GqlEndpoint = GqlEndpoint {
    query_id: "mbRO74GrOvSfRcJnlMapnQ",
    operation: "CreateRetweet",
};
pub const DELETE_RETWEET: GqlEndpoint = GqlEndpoint {
    query_id: "ZyZigVsNiFO6v1dEks1eWg",
    operation: "DeleteRetweet",
};
pub const CREATE_BOOKMARK: GqlEndpoint = GqlEndpoint {
    query_id: "aoDbu3RHznuiSkQ9aNM67Q",
    operation: "CreateBookmark",
};
pub const BOOKMARK_TO_FOLDER: GqlEndpoint = GqlEndpoint {
    query_id: "4KHZvvNbHNf07bsgnL9gWA",
    operation: "bookmarkTweetToFolder",
};
pub const DELETE_BOOKMARK: GqlEndpoint = GqlEndpoint {
    query_id: "Wlmlj2-xzyS1GN3a6cj-mQ",
    operation: "DeleteBookmark",
};
pub const BOOKMARKS: GqlEndpoint = GqlEndpoint {
    query_id: "qToeLeMs43Q8cr7tRYXmaQ",
    operation: "Bookmarks",
};
pub const BOOKMARK_FOLDER_TIMELINE: GqlEndpoint = GqlEndpoint {
    query_id: "8HoabOvl7jl9IC1Aixj-vg",
    operation: "BookmarkFolderTimeline",
};
pub const BOOKMARKS_ALL_DELETE: GqlEndpoint = GqlEndpoint {
    query_id: "skiACZKC1GDYli-M8RzEPQ",
    operation: "BookmarksAllDelete",
};
pub const BOOKMARK_FOLDERS_SLICE: GqlEndpoint = GqlEndpoint {
    query_id: "i78YDd0Tza-dV4SYs58kRg",
    operation: "BookmarkFoldersSlice",
};
pub const EDIT_BOOKMARK_FOLDER: GqlEndpoint = GqlEndpoint {
    query_id: "a6kPp1cS1Dgbsjhapz1PNw",
    operation: "EditBookmarkFolder",
};
pub const DELETE_BOOKMARK_FOLDER: GqlEndpoint = GqlEndpoint {
    query_id: "2UTTsO-6zs93XqlEUZPsSg",
    operation: "DeleteBookmarkFolder",
};
pub const CREATE_BOOKMARK_FOLDER: GqlEndpoint = GqlEndpoint {
    query_id: "6Xxqpq8TM_CREYiuof_h5w",
    operation: "createBookmarkFolder",
};
pub const FOLLOWERS: GqlEndpoint = GqlEndpoint {
    query_id: "gC_lyAxZOptAMLCJX5UhWw",
    operation: "Followers",
};
pub const BLUE_VERIFIED_FOLLOWERS: GqlEndpoint = GqlEndpoint {
    query_id: "VmIlPJNEDVQ29HfzIhV4mw",
    operation: "BlueVerifiedFollowers",
};
pub const FOLLOWERS_YOU_KNOW: GqlEndpoint = GqlEndpoint {
    query_id: "f2tbuGNjfOE8mNUO5itMew",
    operation: "FollowersYouKnow",
};
pub const FOLLOWING: GqlEndpoint = GqlEndpoint {
    query_id: "2vUj-_Ek-UmBVDNtd8OnQA",
    operation: "Following",
};
pub const USER_CREATOR_SUBSCRIPTIONS: GqlEndpoint = GqlEndpoint {
    query_id: "Wsm5ZTCYtg2eH7mXAXPIgw",
    operation: "UserCreatorSubscriptions",
};
pub const USER_DM_REACTION_MUTATION_ADD_MUTATION: GqlEndpoint = GqlEndpoint {
    query_id: "VyDyV9pC2oZEj6g52hgnhA",
    operation: "useDMReactionMutationAddMutation",
};
pub const USER_DM_REACTION_MUTATION_REMOVE_MUTATION: GqlEndpoint = GqlEndpoint {
    query_id: "bV_Nim3RYHsaJwMkTXJ6ew",
    operation: "useDMReactionMutationRemoveMutation",
};
pub const DM_MESSAGE_DELETE_MUTATION: GqlEndpoint = GqlEndpoint {
    query_id: "BJ6DtxA2llfjnRoRjaiIiw",
    operation: "DMMessageDeleteMutation",
};
pub const ADD_PARTICIPANTS_MUTATION: GqlEndpoint = GqlEndpoint {
    query_id: "oBwyQ0_xVbAQ8FAyG0pCRA",
    operation: "AddParticipantsMutation",
};
pub const CREATE_LIST: GqlEndpoint = GqlEndpoint {
    query_id: "4lSOF4GqldI-NbiFET4ofQ",
    operation: "CreateList",
};
pub const EDIT_LIST_BANNER: GqlEndpoint = GqlEndpoint {
    query_id: "28NSvzoW3R_byXWtygy_6A",
    operation: "EditListBanner",
};
pub const DELETE_LIST_BANNER: GqlEndpoint = GqlEndpoint {
    query_id: "yvWETplpC2LJ5I-JpmO9kw",
    operation: "DeleteListBanner",
};
pub const UPDATE_LIST: GqlEndpoint = GqlEndpoint {
    query_id: "UzVGAR_brbQw1n3mH_PqRA",
    operation: "UpdateList",
};
pub const LIST_ADD_MEMBER: GqlEndpoint = GqlEndpoint {
    query_id: "E5PskyoAL2YZ6PsJDebfWg",
    operation: "ListAddMember",
};
pub const LIST_REMOVE_MEMBER: GqlEndpoint = GqlEndpoint {
    query_id: "LNR-rIOOs8to-dcgUhLndw",
    operation: "ListRemoveMember",
};
pub const LIST_MANAGEMENT_PAGE_TIMELINE: GqlEndpoint = GqlEndpoint {
    query_id: "47170qwZCt5aFo9cBwFoNA",
    operation: "ListsManagementPageTimeline",
};
pub const LIST_BY_REST_ID: GqlEndpoint = GqlEndpoint {
    query_id: "9hbYpeVBMq8-yB8slayGWQ",
    operation: "ListByRestId",
};
pub const LIST_LATEST_TWEETS_TIMELINE: GqlEndpoint = GqlEndpoint {
    query_id: "HjsWc-nwwHKYwHenbHm-tw",
    operation: "ListLatestTweetsTimeline",
};
pub const LIST_MEMBERS: GqlEndpoint = GqlEndpoint {
    query_id: "BQp2IEYkgxuSxqbTAr1e1g",
    operation: "ListMembers",
};
pub const LIST_SUBSCRIBERS: GqlEndpoint = GqlEndpoint {
    query_id: "74wGEkaBxrdoXakWTWMxRQ",
    operation: "ListSubscribers",
};
pub const SEARCH_COMMUNITY: GqlEndpoint = GqlEndpoint {
    query_id: "daVUkhfHn7-Z8llpYVKJSw",
    operation: "CommunitiesSearchQuery",
};
pub const COMMUNITY_QUERY: GqlEndpoint = GqlEndpoint {
    query_id: "lUBKrilodgg9Nikaw3cIiA",
    operation: "CommunityQuery",
};
pub const COMMUNITY_MEDIA_TIMELINE: GqlEndpoint = GqlEndpoint {
    query_id: "Ht5K2ckaZYAOuRFmFfbHig",
    operation: "CommunityMediaTimeline",
};
pub const COMMUNITY_TWEETS_TIMELINE: GqlEndpoint = GqlEndpoint {
    query_id: "mhwSsmub4JZgHcs0dtsjrw",
    operation: "CommunityTweetsTimeline",
};
pub const COMMUNITIES_MAIN_PAGE_TIMELINE: GqlEndpoint = GqlEndpoint {
    query_id: "4-4iuIdaLPpmxKnA3mr2LA",
    operation: "CommunitiesMainPageTimeline",
};
pub const JOIN_COMMUNITY: GqlEndpoint = GqlEndpoint {
    query_id: "xZQLbDwbI585YTG0QIpokw",
    operation: "JoinCommunity",
};
pub const LEAVE_COMMUNITY: GqlEndpoint = GqlEndpoint {
    query_id: "OoS6Kd4-noNLXPZYHtygeA",
    operation: "LeaveCommunity",
};
pub const REQUEST_TO_JOIN_COMMUNITY: GqlEndpoint = GqlEndpoint {
    query_id: "XwWChphD_6g7JnsFus2f2Q",
    operation: "RequestToJoinCommunity",
};
pub const MEMBERS_SLICE_TIMELINE_QUERY: GqlEndpoint = GqlEndpoint {
    query_id: "KDAssJ5lafCy-asH4wm1dw",
    operation: "membersSliceTimeline_Query",
};
pub const MODERATORS_SLICE_TIMELINE_QUERY: GqlEndpoint = GqlEndpoint {
    query_id: "9KI_r8e-tgp3--N5SZYVjg",
    operation: "moderatorsSliceTimeline_Query",
};
pub const COMMUNITY_TWEET_SEARCH_MODULE_QUERY: GqlEndpoint = GqlEndpoint {
    query_id: "5341rmzzvdjqfmPKfoHUBw",
    operation: "CommunityTweetSearchModuleQuery",
};

/// REST v1.1 API endpoints.
pub mod v11 {
    use crate::constants::DOMAIN;

    /// Build v1.1 URL.
    pub fn url(path: &str) -> String {
        format!("https://{DOMAIN}/i/api/1.1/{path}")
    }

    /// Build api.x.com v1.1 URL.
    pub fn api_url(path: &str) -> String {
        if let Ok(base) = std::env::var("TWIKIT_RS_V11_API_BASE") {
            return format!("{}/1.1/{path}", base.trim_end_matches('/'));
        }
        format!("https://api.{DOMAIN}/1.1/{path}")
    }

    /// Guest activation endpoint.
    pub fn guest_activate() -> String {
        api_url("guest/activate.json")
    }

    pub fn account_logout() -> String {
        api_url("account/logout.json")
    }

    pub fn onboarding_task() -> String {
        api_url("onboarding/task.json")
    }

    pub fn onboarding_sso_init() -> String {
        api_url("onboarding/sso_init.json")
    }

    pub fn settings() -> String {
        api_url("account/settings.json")
    }

    pub fn users_show() -> String {
        api_url("users/show.json")
    }

    /// Media upload endpoint.
    pub fn upload_media() -> String {
        format!("https://upload.{DOMAIN}/i/media/upload.json")
    }

    pub fn upload_media_2() -> String {
        format!("https://upload.{DOMAIN}/i/media/upload2.json")
    }

    pub fn create_media_metadata() -> String {
        api_url("media/metadata/create.json")
    }

    pub fn create_card() -> String {
        format!("https://caps.{DOMAIN}/v2/cards/create.json")
    }

    pub fn vote() -> String {
        format!("https://caps.{DOMAIN}/v2/capi/passthrough/1")
    }

    pub fn reverse_geocode() -> String {
        api_url("geo/reverse_geocode.json")
    }

    pub fn search_geo() -> String {
        api_url("geo/search.json")
    }

    pub fn get_place(id: &str) -> String {
        api_url(&format!("geo/id/{id}.json"))
    }

    pub fn create_friendships() -> String {
        url("friendships/create.json")
    }

    pub fn destroy_friendships() -> String {
        url("friendships/destroy.json")
    }

    pub fn create_blocks() -> String {
        url("blocks/create.json")
    }

    pub fn destroy_blocks() -> String {
        url("blocks/destroy.json")
    }

    pub fn create_mutes() -> String {
        url("mutes/users/create.json")
    }

    pub fn destroy_mutes() -> String {
        url("mutes/users/destroy.json")
    }

    pub fn guide() -> String {
        format!("https://{DOMAIN}/i/api/2/guide.json")
    }

    pub fn available_trends() -> String {
        api_url("trends/available.json")
    }

    /// Direct message creation endpoint.
    pub fn dm_new() -> String {
        url("dm/new2.json")
    }

    /// Trends endpoint.
    pub fn trends_place() -> String {
        api_url("trends/place.json")
    }

    pub fn followers_list() -> String {
        api_url("followers/list.json")
    }

    pub fn friends_list() -> String {
        api_url("friends/list.json")
    }

    pub fn followers_ids() -> String {
        api_url("followers/ids.json")
    }

    pub fn friends_ids() -> String {
        api_url("friends/ids.json")
    }

    pub fn dm_inbox() -> String {
        url("dm/inbox_initial_state.json")
    }

    pub fn dm_conversation(conversation_id: &str) -> String {
        url(&format!("dm/conversation/{conversation_id}.json"))
    }

    pub fn conversation_update_name(group_id: &str) -> String {
        url(&format!("dm/conversation/{group_id}/update_name.json"))
    }

    pub fn notifications_all() -> String {
        format!("https://{DOMAIN}/i/api/2/notifications/all.json")
    }

    pub fn notifications_verified() -> String {
        format!("https://{DOMAIN}/i/api/2/notifications/verified.json")
    }

    pub fn notifications_mentions() -> String {
        format!("https://{DOMAIN}/i/api/2/notifications/mentions.json")
    }

    pub fn live_pipeline_events() -> String {
        format!("https://api.{DOMAIN}/live_pipeline/events")
    }

    pub fn live_pipeline_update_subscriptions() -> String {
        api_url("live_pipeline/update_subscriptions")
    }

    pub fn user_state() -> String {
        format!("https://api.{DOMAIN}/help-center/forms/api/prod/user_state.json")
    }
}
