# frozen_string_literal: true

require_relative "text"
values = [nil, "", "Ada"]
size = 0
100_000.times do
  values.each { |name| size += Text.display_name(name).length }
end
puts size
