Pod::Spec.new do |s|
  # Not GoogleCast, which is the name of Google's own framework
  s.name           = 'WatchClubGoogleCast'
  s.version        = '1.0.0'
  s.summary        = "Google's Cast SDK for WatchClub's mobile app"
  s.author         = 'WatchClub'
  s.homepage       = 'https://github.com/nat-e/watch_club'
  # Not tvOS, which Google's SDK doesn't run on: builds for TVs leave the module out
  s.platforms      = { :ios => '16.4' }
  s.source         = { git: '' }
  s.static_framework = true

  s.dependency 'ExpoModulesCore'
  s.dependency 'google-cast-sdk', '4.8.6'

  s.pod_target_xcconfig = { 'DEFINES_MODULE' => 'YES' }
  s.source_files = '**/*.swift'
end
